"""Aggregate saved binary predictions and compare with calibrated forecasts."""
import random

from tools.record_data_rows import _label, _memory, _nano, _records, _schema, _simulation

SCALE = 10**9


def _predictions(data, form, fields, rows):
    for text, y in _records(data, form, fields, rows):
        p = _nano(text)
        if not 0 <= p <= SCALE or y not in (0, 1):
            raise ValueError("expected a probability and a binary outcome")
        yield p, y


def _score(histogram, rows, bins, seed, draws, percentile):
    # Assign all ties to their common middle rank. Never sort by outcome.
    predicted = [0]*bins
    observed = [0]*bins
    occupied = set()
    squared = 0
    forecasts = []
    for p, count, hits, cumulative in histogram:
        i = (2*cumulative-count)*bins//(2*rows)
        occupied.add(i)
        predicted[i] += count*p
        observed[i] += hits*SCALE
        squared += (SCALE-p)**2*hits + p**2*(count-hits)
        forecasts.append((i, p, count))

    def error(labels):
        return sum(abs(a-b) for a, b in zip(predicted, labels))

    rng = random.Random(seed)
    simulated = []
    for _ in range(draws):
        labels = [0]*bins
        for i, p, count in forecasts:
            hits = sum(rng.randrange(SCALE) < p for _ in range(count))
            labels[i] += hits*SCALE
        simulated.append(error(labels))
    return dict(occupied=len(occupied), error_nano=error(observed),
                brier=squared/(rows*SCALE**2), simulated_total_nano=sum(simulated),
                limit_nano=sorted(simulated)[(draws*percentile-1)//100])


def calibration(revision, dataset, model, forecast, outcome, form, data, rows, *,
                bins, seed, draws, percentile):
    """Use the same predictions and bin membership for every simulated outcome."""
    _label(model)
    fields = {forecast:"text", outcome:"integer"}
    _schema(revision, dataset, fields, data, rows)
    _simulation(seed, draws, percentile)
    if (forecast == outcome or type(bins) is not int or not 1 <= bins <= min(128, rows)
            or rows*draws > 5_000_000):
        raise ValueError("expected distinct columns and bounded bin and simulation sizes")
    with _memory() as db:
        db.execute("CREATE TABLE predictions(p INTEGER, y INTEGER)")
        db.executemany("INSERT INTO predictions VALUES (?,?)",
                       _predictions(data, form, fields, rows))
        groups = db.execute("""SELECT p, count(*), sum(y), sum(count(*)) OVER (ORDER BY p)
                               FROM predictions GROUP BY p ORDER BY p""")
        scores = _score(groups, rows, bins, seed, draws, percentile)
    return dict(revision=revision, dataset=dataset, model=model, forecast=forecast,
                outcome=outcome, complete=True, rows=rows, bins=bins,
                seed=seed, draws=draws, percentile=percentile, **scores)
