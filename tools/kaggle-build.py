# Kaggle notebook cells for the heavy 560-crate build (4 cores / 31GB).
# Paste each ### cell block into one notebook cell, top to bottom.
# Token handling: read from Kaggle Secrets (STUDIO_PAT), passed to git/curl
# via env + GIT_ASKPASS, never printed, never in a URL on a command line.

### CELL 1: toolchain
!sudo apt-get update -qq && sudo apt-get install -y -qq build-essential pkg-config curl xz-utils libasound2-dev libfontconfig-dev libfreetype-dev libuuid-dev libclang-dev clang
!curl -sSf https://sh.rustup.rs -o /tmp/rustup.sh && sh /tmp/rustup.sh -y --default-toolchain 1.93.1 --profile minimal
import os
os.environ["PATH"] = "/root/.cargo/bin:" + os.environ["PATH"]
!rustc --version

### CELL 2: ffmpeg (same BtbN static build as the GUI box)
!curl -sSL -o /tmp/ffmpeg.tar.xz https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-n8.1-latest-linux64-gpl-8.1.tar.xz
!mkdir -p /kaggle/working/ffmpeg && tar -xJf /tmp/ffmpeg.tar.xz -C /kaggle/working/ffmpeg --strip-components=1 && rm /tmp/ffmpeg.tar.xz
!/kaggle/working/ffmpeg/bin/ffmpeg -version | head -1

### CELL 3: clone (token via askpass, never echoed)
import os, subprocess, stat
from kaggle_secrets import UserSecretsClient
token = UserSecretsClient().get_secret("STUDIO_PAT")
askpass = "/kaggle/working/.askpass.sh"
with open(askpass, "w") as f:
    f.write('#!/bin/sh\ncase "$1" in *sername*) echo x-access-token;; *) echo "$STUDIO_PAT";; esac\n')
os.chmod(askpass, 0o700)
genv = dict(os.environ, GIT_ASKPASS=askpass, GIT_TERMINAL_PROMPT="0", STUDIO_PAT=token)
r = subprocess.run(["git","clone","--branch","qa/interpreter-gui","--single-branch",
                    "https://github.com/elmohamdy9-alt/elmohamdy-studio.git","/kaggle/working/studio"],
                   env=genv, capture_output=True, text=True)
print(r.stdout[-500:]); print(r.stderr[-500:].replace(token, "***"))
assert r.returncode == 0, "clone failed"
os.chdir("/kaggle/working/studio")
print(subprocess.run(["git","log","--oneline","-1"], capture_output=True, text=True).stdout)

### CELL 4: build
import os, subprocess
env = dict(os.environ,
    FFMPEG_DIR="/kaggle/working/ffmpeg",
    PKG_CONFIG_PATH="/kaggle/working/ffmpeg/lib/pkgconfig:/usr/lib/x86_64-linux-gnu/pkgconfig",
    LD_LIBRARY_PATH="/kaggle/working/ffmpeg/lib",
    CARGO_BUILD_JOBS="4", CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_DEBUG="0",
    LIBCLANG_PATH="/usr/lib/llvm-14/lib",
    BINDGEN_EXTRA_CLANG_ARGS="-I/usr/include -I/usr/include/x86_64-linux-gnu")
with open("/kaggle/working/build.log", "w") as log:
    r = subprocess.run(["cargo","build","--locked","-p","concat"], env=env,
                       stdout=log, stderr=subprocess.STDOUT, text=True)
print("exit", r.returncode)
!tail -5 /kaggle/working/build.log
!ls -la /kaggle/working/studio/target/debug/concat

### CELL 5: package binary + release assets (token in env, never printed)
import os, subprocess, hashlib, glob
subprocess.run("cd /kaggle/working && xz -9 -T4 -c studio/target/debug/concat > concat.xz", shell=True, check=True)
subprocess.run("cd /kaggle/working && split -b 95m -d concat.xz concat.xz.part", shell=True, check=True)
for p in sorted(glob.glob("/kaggle/working/concat.xz.part*")):
    h = hashlib.sha256(open(p,'rb').read()).hexdigest()
    print(os.path.basename(p), os.path.getsize(p), h)
tag = subprocess.run(["git","-C","/kaggle/working/studio","rev-parse","--short","HEAD"],
                     capture_output=True, text=True).stdout.strip()
print("tag", tag)

### CELL 6: push branch + create release and upload parts
import os, subprocess, json, glob
from kaggle_secrets import UserSecretsClient
token = UserSecretsClient().get_secret("STUDIO_PAT")
genv = dict(os.environ, GIT_ASKPASS="/kaggle/working/.askpass.sh", GIT_TERMINAL_PROMPT="0", STUDIO_PAT=token)
r = subprocess.run(["git","-C","/kaggle/working/studio","push","origin","qa/interpreter-gui"],
                   env=genv, capture_output=True, text=True)
print(r.stdout[-300:]); print(r.stderr[-300:].replace(token, "***"))
tag = "build-" + subprocess.run(["git","-C","/kaggle/working/studio","rev-parse","--short","HEAD"],
                                capture_output=True, text=True).stdout.strip()
hdr = ["-H", "Authorization: Bearer " + token, "-H", "Accept: application/vnd.github+json"]
r = subprocess.run(["curl","-sS","-X","POST","https://api.github.com/repos/elmohamdy9-alt/elmohamdy-studio/releases",
                    *hdr, "-d", json.dumps({"tag_name": tag, "target_commitish": "qa/interpreter-gui",
                                            "name": tag, "body": "Kaggle build"})],
                   capture_output=True, text=True)
rel = json.loads(r.stdout); upload_url = rel["upload_url"].split("{")[0]
print("release", rel.get("html_url",""))
for p in sorted(glob.glob("/kaggle/working/concat.xz.part*")):
    r = subprocess.run(["curl","-sS","-X","POST", upload_url + "?name=" + os.path.basename(p),
                        *hdr, "-H", "Content-Type: application/octet-stream", "--data-binary", "@" + p],
                       capture_output=True, text=True)
    print(os.path.basename(p), "uploaded", json.loads(r.stdout).get("state", r.stdout[:200]))
print("DONE")
