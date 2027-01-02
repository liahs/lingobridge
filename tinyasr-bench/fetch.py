"""Download TinyASR (Apache-2.0) and the packs the benchmark clips need."""
import gzip, pathlib, subprocess, urllib.request
here = pathlib.Path(__file__).parent
COMMIT = "82df8aaa266baacd80f54f80459028dd24e55b31"
REPO = "https://github.com/dkaraush/tinyasr"
src, models = here / "tinyasr", here / "models"
models.mkdir(exist_ok=True)
if not src.exists():
    # Sparse, so the 1.3 GB of models in the repository are not downloaded.
    git = lambda *a: subprocess.run(["git", "-C", str(src), *a], check=True)
    subprocess.run(["git", "clone", "-q", "--filter=blob:none", "--no-checkout", REPO, str(src)], check=True)
    git("sparse-checkout", "set", "src", "include")
    git("checkout", "-q", COMMIT)
for name in ["en-ru-uk.tzf", "hi-mr-ur.tzf", "fr-de.tzf", "zh.tzf", "tinylid.bin", "silero_vad.onnx"]:
    out = models / name
    if not out.exists():
        url = f"{REPO}/raw/{COMMIT}/models/{name}.gz"
        out.write_bytes(gzip.decompress(urllib.request.urlopen(url).read()))
    print(name, out.stat().st_size // 1_000_000, "MB")
