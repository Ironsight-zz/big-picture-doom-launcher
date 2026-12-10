#!/usr/bin/env python3
"""Push the Big Picture Doom Launcher repo to GitHub and drive the static-linux CI build.

Usage:
  python push.py push [token] [public]   create repo, upload files, dispatch workflow
  python push.py poll [token]            watch build-linux, then fetch artifacts
  python push.py artifacts [token] [id] download artifacts of a finished run

Token: GH_TOKEN env var, or argv (classic PAT with `repo` scope).
"""
import sys, os, json, base64, time, hashlib, zipfile, tarfile
import urllib.request, urllib.error

API = "https://api.github.com"
REPO = "big-picture-doom-launcher"
WF = "build-linux"
MSG = "v0.1.2: gamepad access to the PWAD X button; wad-folder browser dives (A) and START picks the folder"
ROOT = os.path.dirname(os.path.abspath(__file__))


def api(method, path, token, body=None, accept=None, timeout=180):
    url = path if path.startswith("http") else API + path
    hdr = {"Authorization": "Bearer " + token, "User-Agent": "bpdl-push",
           "Accept": accept or "application/vnd.github+json",
           "X-GitHub-Api-Version": "2022-11-28"}
    data = json.dumps(body).encode() if isinstance(body, dict) else None
    if data:
        hdr["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, method=method, headers=hdr)
    for attempt in range(3):
        try:
            with urllib.request.urlopen(req, timeout=timeout) as r:
                raw = r.read()
                ct = r.headers.get("Content-Type", "")
                return getattr(r, "status", 200), (json.loads(raw) if "json" in ct else raw)
        except urllib.error.HTTPError as e:
            raw = e.read()
            try:
                raw = json.loads(raw)
            except Exception:
                pass
            if e.code == 403 and e.headers.get("Retry-After") and attempt < 2:
                time.sleep(min(int(e.headers["Retry-After"]), 60))
            else:
                return e.code, raw
        except Exception:
            if attempt < 2:
                time.sleep(5)
            else:
                raise


def die(what, st, body):
    msg = body if isinstance(body, str) else repr(body)[:400]
    print("FAILED %s: HTTP %s\n%s" % (what, st, msg))
    sys.exit(1)


def sha(b):
    return hashlib.sha256(b).hexdigest()


def collect():
    tops = ["Cargo.toml", "Cargo.lock", ".gitignore", ".cargo/config.toml", "README.md", "bpdl.yaml",
            ".github/workflows/build.yml",
            ".github/workflows/build-linux.yml", "push.py", "release.py", "font.ttf",
            "src/main.rs", "libs/SDL2.dll", "libs/SDL2.lib",
            "libs/SDL2_ttf.dll", "libs/SDL2_ttf.lib"]
    out = []
    for t in tops:
        if os.path.isfile(os.path.join(ROOT, t.replace("/", os.sep))):
            out.append(t)
    for base, _, names in os.walk(os.path.join(ROOT, "packaging")):
        for n in sorted(names):
            rel = os.path.relpath(os.path.join(base, n), ROOT).replace("\\", "/")
            if rel not in out:
                out.append(rel)
    return out


def git_fallback(owner, name, token):
    """The REST refs endpoint can 404 even with full permissions - push via the git protocol."""
    import shutil, subprocess
    git = shutil.which("git")
    if not git:
        for c in (r"C:\Users\asmit\minGit\cmd\git.exe", r"C:\Program Files\Git\cmd\git.exe"):
            if os.path.isfile(c):
                git = c
                break
    if not git:
        sys.exit("refs endpoint unusable and no git found - install git or push manually")
    work = os.path.join(ROOT, ".gittmp")
    if os.path.isdir(work):
        def _unblock(func, path, err):
            try:
                os.chmod(path, 0o600)
            except OSError:
                pass
            try:
                func(path)
            except OSError:
                pass
        shutil.rmtree(work, onexc=_unblock)
    url = "https://x-access-token:%s@github.com/%s/%s.git" % (token, owner, name)
    r = subprocess.run([git, "clone", url, work], capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit("git clone failed: " + (r.stderr or "")[-300:])
    for f in collect():
        src = os.path.join(ROOT, f.replace("/", os.sep))
        dst = os.path.join(work, f.replace("/", os.sep))
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copy2(src, dst)
    subprocess.run([git, "-C", work, "config", "user.name", "Ironsight-zz"], capture_output=True)
    subprocess.run([git, "-C", work, "config", "user.email", "ironsight-zz@users.noreply.github.com"], capture_output=True)
    subprocess.run([git, "-C", work, "add", "-A"], capture_output=True)
    r = subprocess.run([git, "-C", work, "commit", "-m", MSG], capture_output=True, text=True)
    if r.returncode != 0 and "nothing to commit" not in (r.stdout or ""):
        sys.exit("git commit failed: " + (r.stderr or "")[-300:])
    r = subprocess.run([git, "-C", work, "push", "origin", "main"], capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit("git push failed: " + (r.stderr or "")[-300:])
    shutil.rmtree(work, ignore_errors=True)
    print("== pushed via git protocol")


def push(token, public):
    st, me = api("GET", "/user", token)
    if st != 200:
        die("user", st, me)
    login = me["login"]
    print("== user:", login)
    st, r = api("GET", "/repos/%s/%s" % (login, REPO), token)
    if st == 200:
        full = r["full_name"]
        print("== repo exists:", full)
    elif st == 404:
        st, r = api("POST", "/user/repos", token, {"name": REPO, "private": not public,
                   "description": "Big Picture Doom Launcher (BPDL) - fullscreen DOOM launcher (Rust + SDL2) + idgames browser"})
        if st not in (200, 201):
            die("create repo", st, r)
        full = r["full_name"]
        print("== repo created:", full)
    else:
        die("repo lookup", st, r)
    owner, name = full.split("/")
    default_branch = r.get("default_branch") or "main"
    tree = []
    seeded = False
    for f in collect():
        with open(os.path.join(ROOT, f.replace("/", os.sep)), "rb") as fh:
            raw = fh.read()
        st, bl = api("POST", "/repos/%s/%s/git/blobs" % (owner, name), token,
                     {"content": base64.b64encode(raw).decode(), "encoding": "base64"})
        if st == 409 and not seeded:
            # empty repo: the git endpoints need one commit to exist; seed one
            seeded = True
            print("== repo empty, seeding bootstrap commit")
            api("POST", "/repos/%s/%s/contents/README.md" % (owner, name), token,
                {"content": base64.b64encode(b"# Big Picture Doom Launcher\n").decode(),
                 "message": "Bootstrap [skip ci]"})
            st, bl = api("POST", "/repos/%s/%s/git/blobs" % (owner, name), token,
                         {"content": base64.b64encode(raw).decode(), "encoding": "base64"})
        if st not in (200, 201):
            die("blob " + f, st, bl)
        tree.append({"path": f, "mode": "100644", "type": "blob", "sha": bl["sha"]})
    print("== uploaded %d blobs" % len(tree))
    st, tr = api("POST", "/repos/%s/%s/git/trees" % (owner, name), token, {"tree": tree})
    if st not in (200, 201):
        die("tree", st, tr)
    st, com = api("POST", "/repos/%s/%s/git/commits" % (owner, name), token,
                  {"message": MSG, "tree": tr["sha"]})
    if st not in (200, 201):
        die("commit", st, com)
    print("== commit:", com["sha"])
    st, _ = api("POST", "/repos/%s/%s/refs" % (owner, name), token,
                {"ref": "refs/heads/main", "sha": com["sha"]})
    if st in (200, 201):
        print("== branch main updated")
    else:
        # 422 = branch exists (force it); 404 = refs endpoint unusable (git fallback)
        st2, _ = api("PATCH", "/repos/%s/%s/refs/heads/main" % (owner, name), token,
                     {"sha": com["sha"], "force": True})
        if st2 in (200, 201):
            print("== branch main force-updated")
        else:
            print("== refs endpoint unusable (HTTP %s/%s), falling back to git protocol" % (st, st2))
            git_fallback(owner, name, token)
    if default_branch != "main":
        api("PATCH", "/repos/%s/%s" % (owner, name), token, {"default_branch": "main"})
        api("DELETE", "/repos/%s/%s/refs/heads/%s" % (owner, name, default_branch), token)
        print("== default branch -> main (dropped %s)" % default_branch)
    st, _ = api("POST", "/repos/%s/%s/actions/workflows/%s.yml/dispatches"
                % (owner, name, WF), token, {"ref": "main"})
    print("== workflow dispatched (http %s)" % st)


def poll(token):
    st, me = api("GET", "/user", token)
    if st != 200:
        die("user", st, me)
    login = me["login"]
    last = None
    for i in range(90):
        st, rl = api("GET", "/repos/%s/%s/actions/runs?per_page=30" % (login, REPO), token)
        if st != 200:
            die("runs", st, rl)
        cur = [r for r in rl.get("workflow_runs", [])
               if r.get("name") == WF and r.get("head_branch") == "main"]
        if cur:
            r = cur[0]
            line = "[%s] run %s: %s %s" % (time.strftime("%H:%M:%S"), r["id"],
                                           r.get("status"), r.get("conclusion") or "-")
            if line != last:
                print(line, flush=True)
                last = line
            if r.get("status") == "completed":
                print("== conclusion:", r.get("conclusion"))
                return r["id"]
        time.sleep(20)
    sys.exit("poll timeout")


def dl_zip(url, token):
    """Artifact zips 302 to blob storage; re-sending the auth header there 401s,
    so follow redirects manually and drop auth when the host changes."""
    import http.client as hc
    from urllib.parse import urlsplit
    cur, auth = url, True
    while True:
        u = urlsplit(cur)
        conn = hc.HTTPSConnection(u.netloc, timeout=600)
        h = {"User-Agent": "bpdl", "Accept": "application/vnd.github+json"}
        if auth:
            h["Authorization"] = "Bearer " + token
        conn.request("GET", u.path + (("?" + u.query) if u.query else ""), headers=h)
        r = conn.getresponse()
        body = r.read()
        if r.status in (301, 302, 307, 308) and r.getheader("Location"):
            nxt = r.getheader("Location")
            auth = urlsplit(nxt).netloc == u.netloc
            conn.close()
            cur = nxt
            continue
        return r.status, body


def artifacts(token, run_id):
    st, me = api("GET", "/user", token)
    if st != 200:
        die("user", st, me)
    login = me["login"]
    st, al = api("GET", "/repos/%s/%s/actions/runs/%s/artifacts"
                 % (login, REPO, run_id), token)
    if st != 200:
        die("artifacts", st, al)
    out = os.path.join(ROOT, "dist", "artifacts")
    os.makedirs(out, exist_ok=True)
    for a in al.get("artifacts", []):
        print("== artifact: %-28s %s bytes" % (a["name"], a.get("size_in_bytes")))
        st, data = dl_zip(a["archive_download_url"], token)
        if st != 200:
            die("artifact dl " + a["name"], st, data)
        zp = os.path.join(out, a["name"] + ".zip")
        with open(zp, "wb") as fh:
            fh.write(data)
        print("   ->", zp)
        with zipfile.ZipFile(zp) as z:
            z.extractall(out)
    for n in sorted(os.listdir(out)):
        if n.endswith(".tar.gz"):
            src = os.path.join(out, n)
            dst = os.path.join(ROOT, "dist", n)
            with tarfile.open(src) as t:
                t.extractall(os.path.join(ROOT, "dist"))
            print("== extracted:", dst, os.path.getsize(dst), "bytes")
            with open(dst, "rb") as fh:
                print("   sha256:", sha(fh.read()))
    b = os.path.join(ROOT, "dist", "bpdl-linux-x86_64")
    if os.path.isdir(b):
        for n in sorted(os.listdir(b)):
            p = os.path.join(b, n)
            if os.path.isfile(p):
                print("   bundle:", n, os.path.getsize(p), "bytes")


def main():
    args = sys.argv[1:]
    cmd = args[0] if args else "push"
    rest = args[1:]
    tok = os.environ.get("GH_TOKEN")
    if not tok and rest and rest[0].startswith(("ghp_", "github_pat_", "gho_")):
        tok = rest[0]
        rest = rest[1:]
    if not tok:
        sys.exit("no token (GH_TOKEN env or argv)")
    if cmd == "push":
        push(tok, "public" in rest)
    elif cmd == "poll":
        artifacts(tok, poll(tok))
    elif cmd == "artifacts":
        artifacts(tok, rest[0] if rest else poll(tok))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
