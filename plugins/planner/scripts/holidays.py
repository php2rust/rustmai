#!/usr/bin/env python3
"""Writes the holidays of Yasumi as rules, which the plugin reads.

    docker cp holidays.php KIMAI:/tmp/holidays.php
    docker exec -w /opt/kimai KIMAI php -d memory_limit=3G /tmp/holidays.php 1970 2100 > years.json
    python3 holidays.py years.json > ../holidays.json

A calendar has its name and its holidays in the order of Yasumi. A holiday is
`[key, name, type, substituted name, {rule: years}]`. A rule is a day
(`12-25`), the days after Easter (`e-47`), the day of a week in a month
(`9.3.2`, the third Tuesday of September) or the last one (`5.l.1`). The years
are ranges (`1970-2013`). The script reads its own result again and stops if a
year is not the same.
"""

import collections
import datetime
import json
import sys

Date = datetime.date


def easter(year: int) -> Date:
    """The Sunday of Easter in the calendar of the West."""
    a, b, c = year % 19, year // 100, year % 100
    d, e = b // 4, b % 4
    g = (8 * b + 13) // 25
    h = (19 * a + b - d - g + 15) % 30
    i, k = c // 4, c % 4
    m = (32 + 2 * e + 2 * i - h - k) % 7
    n = (a + 11 * h + 22 * m) // 451
    month, day = divmod(h + m - 7 * n + 114, 31)
    return Date(year, month, day + 1)


def rules(date: Date, year: int) -> list[str]:
    """All rules that give a date, the simplest one first."""
    weekday = date.isoweekday()
    found = [f"{date:%m-%d}", f"e{(date - easter(year)).days:+d}", f"{date.month}.{(date.day + 6) // 7}.{weekday}"]
    if (date + datetime.timedelta(days=7)).month != date.month:
        found.append(f"{date.month}.l.{weekday}")
    return found if date.year == year else [str(date)]


def day(rule: str, year: int) -> Date:
    """The date of a rule in a year."""
    if rule.startswith("e"):
        return easter(year) + datetime.timedelta(days=int(rule[1:]))
    if "." not in rule:
        return Date.fromisoformat(rule if len(rule) > 5 else f"{year}-{rule}")
    month, place, weekday = rule.split(".")
    if place == "l":
        last = Date(year + int(month) // 12, int(month) % 12 + 1, 1) - datetime.timedelta(days=1)
        return last - datetime.timedelta(days=(last.isoweekday() - int(weekday)) % 7)
    first = Date(year, int(month), 1)
    return first + datetime.timedelta(days=(int(weekday) - first.isoweekday()) % 7 + 7 * (int(place) - 1))


def ranges(years: list[int]) -> str:
    """Years as text, such as `1970-1980,1985`."""
    parts: list[list[int]] = []
    for year in years:
        if parts and parts[-1][1] == year - 1:
            parts[-1][1] = year
        else:
            parts.append([year, year])
    return ",".join(str(a) if a == b else f"{a}-{b}" for a, b in parts)


def expand(text: str) -> list[int]:
    """The years of a text."""
    ends = [part.split("-") for part in text.split(",")]
    return [year for end in ends for year in range(int(end[0]), int(end[-1]) + 1)]


def compress(dates: dict[int, Date]) -> dict[str, str]:
    """The fewest rules for the dates, the one with the most years first."""
    result = {}
    left = dict(dates)
    while left:
        counts = collections.Counter(rule for year, date in left.items() for rule in rules(date, year))
        best = counts.most_common(1)[0][0]
        years = [year for year, date in left.items() if best in rules(date, year)]
        result[best] = ranges(years)
        left = {year: date for year, date in left.items() if year not in years}
    return result


def order(years: list[list[tuple]]) -> list[tuple]:
    """The holidays in an order that keeps those on the same day as they are."""
    after = collections.defaultdict(set)
    names = list(dict.fromkeys(item[0] for year in years for item in year))
    for year in years:
        for (one, a), (two, b) in zip(year, year[1:]):
            if a == b:
                after[two].add(one)
    result: list[tuple] = []

    def add(name: tuple, path: tuple) -> None:
        if name in path:
            raise SystemExit(f"The order of {name} changes between two years")
        if name not in result:
            for one in names:
                if one in after[name]:
                    add(one, (*path, name))
            result.append(name)

    for name in names:
        add(name, ())
    return result


def main() -> None:
    """Writes the file."""
    with open(sys.argv[1], encoding="utf-8") as file:
        data = json.load(file)
    calendars = {}
    for code, calendar in data["calendars"].items():
        years = {
            int(year): [
                ((key, name, kind, of[1] if of else None), Date.fromisoformat(date))
                for key, date, kind, name, of in holidays
            ]
            for year, holidays in calendar["years"].items()
        }
        dates: dict[tuple, dict[int, Date]] = collections.defaultdict(dict)
        for year, holidays in years.items():
            for name, date in holidays:
                dates[name][year] = date
        entries = [[*name, compress(dates[name])] for name in order(list(years.values()))]
        for year, holidays in years.items():
            again = [
                (tuple(names), day(rule, year))
                for *names, found in entries
                for rule, text in found.items()
                if year in expand(text)
            ]
            if sorted(again, key=lambda item: item[1]) != holidays:
                raise SystemExit(f"{code} {year} is not the same")
        calendars[code] = {"provider": calendar["provider"], "holidays": entries}
    lines = [
        f'"first_year": {min(years)}, "last_year": {max(years)}',
        '"locales": ' + json.dumps(data["locales"]),
        '"substitutes": ' + json.dumps(data["substitutes"], ensure_ascii=False),
        '"names": [\n' + ",\n".join(json.dumps(name or {}, ensure_ascii=False) for name in data["names"]) + "\n]",
        '"calendars": {\n'
        + ",\n".join(f"{json.dumps(code)}: {json.dumps(calendar, ensure_ascii=False)}" for code, calendar in calendars.items())
        + "\n}",
    ]
    print("{\n" + ",\n".join(lines) + "\n}")


if __name__ == "__main__":
    main()
