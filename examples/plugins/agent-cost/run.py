#!/usr/bin/env python3
import collections
import datetime
import json
import os
import sys

PERIODS = {"today": 0, "week": 6, "month": 29}
FIELDS = ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens")
PRICE_KEYS = {
    "input_tokens": "input",
    "cache_creation_input_tokens": "cache_write",
    "cache_read_input_tokens": "cache_read",
    "output_tokens": "output",
}
TEXTS = {
    "en": {
        "title": "Claude Code usage, {label} (local logs, one entry per request)",
        "today": "today",
        "week": "last 7 days",
        "month": "last 30 days",
        "nodir": "No Claude Code logs found in {path}.",
        "none": "No requests in that period.",
        "total": "Requests: {requests}",
        "tokens": "Tokens: input {input_tokens} | cache write {cache_creation_input_tokens} | cache read {cache_read_input_tokens} | output {output_tokens}",
        "by_model": "By model",
        "by_project": "By project (top 10)",
        "cost": "Estimated cost with your prices: {cost}",
        "cost_missing_prices": "Cost not shown for: {models}",
        "no_prices": "Cost: not shown. Claude Code logs do not record a price. Put your own per-million-token prices in {path} to get an estimate.",
        "unverified": "Not verified and not read: Codex, Gemini and other agents (their log formats were not checked).",
    },
    "es": {
        "title": "Uso de Claude Code, {label} (registros locales, una entrada por petición)",
        "today": "hoy",
        "week": "últimos 7 días",
        "month": "últimos 30 días",
        "nodir": "No se encontraron registros de Claude Code en {path}.",
        "none": "No hay peticiones en ese periodo.",
        "total": "Peticiones: {requests}",
        "tokens": "Tokens: entrada {input_tokens} | escritura de caché {cache_creation_input_tokens} | lectura de caché {cache_read_input_tokens} | salida {output_tokens}",
        "by_model": "Por modelo",
        "by_project": "Por proyecto (los 10 primeros)",
        "cost": "Coste estimado con tus precios: {cost}",
        "cost_missing_prices": "Coste no mostrado para: {models}",
        "no_prices": "Coste: no se muestra. Los registros de Claude Code no guardan el precio. Pon tus precios por millón de tokens en {path} para obtener una estimación.",
        "unverified": "No verificado y no leído: Codex, Gemini y otros agentes (no se comprobó el formato de sus registros).",
    },
}


def language():
    for name in ("LC_ALL", "LC_MESSAGES", "LANG"):
        value = os.environ.get(name, "")
        if value:
            return "es" if value.lower().startswith("es") else "en"
    return "en"


def home():
    return os.path.expanduser("~")


def projects_dir():
    return os.path.join(home(), ".claude", "projects")


def prices_path():
    base = os.environ.get("XDG_CONFIG_HOME") or os.path.join(home(), ".config")
    return os.path.join(base, "monkeyshell", "agent-cost-prices.json")


def window_start(period, now):
    days = PERIODS[period]
    start = now.replace(hour=0, minute=0, second=0, microsecond=0) - datetime.timedelta(days=days)
    return start


def parse_time(value):
    try:
        moment = datetime.datetime.fromisoformat(str(value).replace("Z", "+00:00"))
    except ValueError:
        return None
    if moment.tzinfo is None:
        moment = moment.replace(tzinfo=datetime.timezone.utc)
    return moment.astimezone()


def iter_files(root, since):
    for folder, _, names in os.walk(root):
        for name in names:
            if not name.endswith(".jsonl"):
                continue
            path = os.path.join(folder, name)
            try:
                if os.path.getmtime(path) >= since.timestamp():
                    yield path
            except OSError:
                continue


def collect(root, since):
    latest = {}
    for path in iter_files(root, since):
        try:
            handle = open(path, encoding="utf-8", errors="replace")
        except OSError:
            continue
        with handle:
            for line in handle:
                if '"usage"' not in line:
                    continue
                try:
                    entry = json.loads(line)
                except ValueError:
                    continue
                if not isinstance(entry, dict) or entry.get("type") != "assistant":
                    continue
                message = entry.get("message")
                if not isinstance(message, dict):
                    continue
                usage = message.get("usage")
                model = message.get("model")
                if not isinstance(usage, dict) or not isinstance(model, str) or model.startswith("<"):
                    continue
                moment = parse_time(entry.get("timestamp"))
                if moment is None or moment < since:
                    continue
                key = (message.get("id") or entry.get("requestId") or entry.get("uuid"), model)
                counts = {field: int(usage.get(field) or 0) if isinstance(usage.get(field) or 0, (int, float)) else 0 for field in FIELDS}
                project = os.path.basename(str(entry.get("cwd") or "").rstrip("/")) or os.path.basename(folder_name(path))
                previous = latest.get(key)
                if previous is None or counts["output_tokens"] >= previous[1]["output_tokens"]:
                    latest[key] = (model, counts, project)
    return list(latest.values())


def folder_name(path):
    return os.path.basename(os.path.dirname(path))


def fmt(number):
    return "{:,}".format(int(number))


def load_prices(path):
    try:
        with open(path, encoding="utf-8") as handle:
            data = json.load(handle)
    except (OSError, ValueError):
        return {}
    return data if isinstance(data, dict) else {}


def model_cost(prices, model, counts):
    entry = prices.get(model)
    if not isinstance(entry, dict):
        return None
    total = 0.0
    for field, key in PRICE_KEYS.items():
        price = entry.get(key, 0)
        if not isinstance(price, (int, float)):
            return None
        total += counts[field] * price / 1_000_000
    return total


def report(rows, period, lang, prices, price_file):
    texts = TEXTS[lang]
    lines = [texts["title"].format(label=texts[period])]
    if not rows:
        lines.append(texts["none"])
        lines.append("")
        lines.append(texts["unverified"])
        return "\n".join(lines) + "\n"
    totals = collections.Counter()
    by_model = collections.defaultdict(collections.Counter)
    by_project = collections.defaultdict(collections.Counter)
    for model, counts, project in rows:
        for field in FIELDS:
            totals[field] += counts[field]
            by_model[model][field] += counts[field]
            by_project[project][field] += counts[field]
        by_model[model]["requests"] += 1
        by_project[project]["requests"] += 1
    lines.append(texts["total"].format(requests=fmt(len(rows))))
    lines.append(texts["tokens"].format(**{field: fmt(totals[field]) for field in FIELDS}))
    lines.append("")
    lines.append(texts["by_model"])
    for model, counts in sorted(by_model.items(), key=lambda item: -sum(item[1][f] for f in FIELDS)):
        everything = sum(counts[f] for f in FIELDS)
        lines.append("  %s: %s requests, %s tokens" % (model, fmt(counts["requests"]), fmt(everything)))
    lines.append("")
    lines.append(texts["by_project"])
    ranked = sorted(by_project.items(), key=lambda item: -sum(item[1][f] for f in FIELDS))[:10]
    for project, counts in ranked:
        everything = sum(counts[f] for f in FIELDS)
        lines.append("  %s: %s requests, %s tokens" % (project, fmt(counts["requests"]), fmt(everything)))
    lines.append("")
    if prices:
        cost = 0.0
        missing = []
        for model, counts in by_model.items():
            value = model_cost(prices, model, counts)
            if value is None:
                missing.append(model)
            else:
                cost += value
        lines.append(texts["cost"].format(cost="$%.2f" % cost))
        if missing:
            lines.append(texts["cost_missing_prices"].format(models=", ".join(sorted(missing))))
    else:
        lines.append(texts["no_prices"].format(path=price_file))
    lines.append("")
    lines.append(texts["unverified"])
    return "\n".join(lines) + "\n"


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    period = argv[0] if argv and argv[0] in PERIODS else "week"
    lang = language()
    root = projects_dir()
    if not os.path.isdir(root):
        sys.stderr.write(TEXTS[lang]["nodir"].format(path=root) + "\n")
        return 1
    since = window_start(period, datetime.datetime.now().astimezone())
    rows = collect(root, since)
    price_file = prices_path()
    sys.stdout.write(report(rows, period, lang, load_prices(price_file), price_file))
    return 0


if __name__ == "__main__":
    sys.exit(main())
