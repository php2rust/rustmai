<?php

/*
 * Records the months and the days of periods, with dates in different time
 * zones:
 *
 *     docker exec -i kimai-ref php < tests/recorded/record_statistic.php > tests/recorded/statistic.json
 */

require '/opt/kimai/vendor/autoload.php';

use App\Entity\User;
use App\Model\DailyStatistic;
use App\Model\MonthlyStatistic;

date_default_timezone_set('UTC');

$cases = [
    'one_year' => ['2026-01-01 00:00:00', 'UTC', '2026-12-31 23:59:59', 'UTC'],
    'from_a_day_in_a_month' => ['2026-01-31 13:00:00', 'Europe/Berlin', '2026-03-01 00:00:00', 'Europe/Berlin'],
    'begin_in_the_east' => ['2026-10-01 00:00:00', 'Asia/Tokyo', '2026-12-31 23:59:59', 'America/New_York'],
    'begin_in_the_west' => ['2026-10-01 00:00:00', 'America/New_York', '2026-12-31 23:59:59', 'Asia/Tokyo'],
    'end_before_begin' => ['2026-03-01 00:00:00', 'UTC', '2026-02-28 23:59:59', 'UTC'],
];

$periods = [];
foreach ($cases as $name => [$begin, $beginZone, $end, $endZone]) {
    $from = new DateTime($begin, new DateTimeZone($beginZone));
    $to = new DateTime($end, new DateTimeZone($endZone));
    $format = fn ($date) => $date->getDate()->format(DATE_ATOM);
    $periods[$name] = [
        'period' => [$begin, $beginZone, $end, $endZone],
        'months' => array_map($format, (new MonthlyStatistic($from, $to, new User()))->getMonths()),
        'last_day' => array_map($format, array_slice((new DailyStatistic($from, $to, new User()))->getDays(), -1)),
    ];
}

echo json_encode($periods, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR), "\n";
