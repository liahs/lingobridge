"""Download a few FLEURS validation clips per language (CC-BY 4.0) for benchmarking."""
import json, pathlib, urllib.request
out = pathlib.Path(__file__).parent
rows = []
for cfg, lang in [("en_us","en"),("ne_np","ne"),("hi_in","hi"),("de_de","de"),("fr_fr","fr"),("cmn_hans_cn","zh")]:
    url = f"https://datasets-server.huggingface.co/rows?dataset=google/fleurs&config={cfg}&split=validation&offset=0&length=5"
    for i, r in enumerate(json.load(urllib.request.urlopen(url))["rows"]):
        name = f"{lang}_{i}.wav"
        if not (out / name).exists(): urllib.request.urlretrieve(r["row"]["audio"][0]["src"], out / name)
        rows.append(f'{name}\t{lang}\t{r["row"]["raw_transcription"]}')
(out / "clips.tsv").write_text("\n".join(rows) + "\n")
print(len(rows), "clips")
