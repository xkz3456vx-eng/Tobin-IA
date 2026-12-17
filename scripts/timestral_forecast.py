# Prévision Timestral (Mistral AI) exécutée en local par Tobin AI.
# Entrée sur stdin : {"model": "...", "series": [nombres], "horizon": n, "offline": bool}
# Sortie sur stdout : {"median": [...], "low": [...], "high": [...]} (quantiles 0,1 et 0,9).
# Installation : pip install git+https://github.com/mistralai/timestral.git
import json
import os
import sys


def main():
    req = json.load(sys.stdin)
    if req.get("offline"):
        os.environ["HF_HUB_OFFLINE"] = "1"
    try:
        import numpy as np
        from timestral import TimestralForecaster
    except ImportError as e:
        print(f"Timestral n'est pas installé pour ce Python ({e.name}).", file=sys.stderr)
        sys.exit(3)
    model = TimestralForecaster.from_pretrained(req["model"])
    series = np.array([np.nan if v is None else float(v) for v in req["series"]])
    f = model.forecast(series, prediction_length=int(req["horizon"]))

    def flat(a):
        return [float(x) for x in np.asarray(a).reshape(-1)]

    json.dump(
        {"median": flat(f.median), "low": flat(f.quantile(0.1)), "high": flat(f.quantile(0.9))},
        sys.stdout,
    )


main()
