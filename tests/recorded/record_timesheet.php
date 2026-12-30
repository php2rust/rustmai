<?php
// Records durations, amounts and rounded times of Kimai, for the tests in
// tests/. Run it in the container image of Kimai:
// php record_timesheet.php > timesheet.json
require '/opt/kimai/vendor/autoload.php';
date_default_timezone_set('UTC');
$out = [];
$durations = new App\Utils\Duration();
foreach (['0', '8', '1.5', '1,25', '8.20', '0.01', '1:30', '01:05:59', '100:00', '0:90', '2h', '2H', '90m', '30s', '1h30m', '1h15s', '3m20s', '1h2m3s', '007', '87600000', '87600000.1', '99999999999999999999h'] as $text) {
    try {
        $out['parsed'][] = [$text, $durations->parseDurationString($text)];
    } catch (\Throwable) {
        $out['parsed'][] = [$text, null];
    }
}
foreach ([0, 59, 60, 3599, 3600, 360000, -59, -60, -3661] as $seconds) {
    $out['formatted'][] = [$seconds, $durations->format($seconds)];
}
$modes = ['classic' => new App\Timesheet\RateCalculator\ClassicRateCalculator(), 'decimal' => new App\Timesheet\RateCalculator\DecimalRateCalculator()];
foreach ([[60, 1200, 'EUR'], [85.25, 1200, 'EUR'], [33.333, 2700, 'JPY'], [1.005, 3600, 'USD'], [10, 1234, 'KWD'], [0, 3600, 'EUR'], [-12.5, 3600, null], [1e12, 5000, 'EUR']] as [$rate, $seconds, $currency]) {
    $out['rates'][] = [$rate, $seconds, $currency, $modes['classic']->calculateRate($rate, $seconds, $currency), $modes['decimal']->calculateRate($rate, $seconds, $currency)];
}
$rounders = [new App\Timesheet\Rounding\DefaultRounding(), new App\Timesheet\Rounding\CeilRounding(), new App\Timesheet\Rounding\FloorRounding(), new App\Timesheet\Rounding\ClosestRounding()];
foreach ($rounders as $rounder) {
    foreach (['monday,tuesday, Wednesday', 'sunday', ''] as $days) {
        foreach ([[0, 0, 0], [15, 15, 15], [1, 10, 30]] as [$begin, $end, $duration]) {
            $settings = ['days' => $days, 'begin' => $begin, 'end' => $end, 'duration' => $duration, 'mode' => $rounder->getId()];
            $stored = [];
            foreach ($settings as $key => $value) { $stored['timesheet.rounding.default.' . $key] = (string) $value; }
            $loader = new class($stored) implements App\Configuration\ConfigLoaderInterface {
                public function __construct(private array $stored) {}
                public function getConfigurations(): array { return $this->stored; }
            };
            $service = new App\Timesheet\RoundingService(new App\Configuration\SystemConfiguration($loader, []), $rounders, []);
            foreach ([['2026-03-10 08:07:30', '2026-03-10 09:52:31'], ['2026-03-10 08:08:00', '2026-03-11 00:22:00'], ['2026-03-10 23:59:59', '2026-03-10 23:59:59']] as [$from, $to]) {
                $record = new App\Entity\Timesheet();
                $zone = new DateTimeZone('Asia/Kathmandu');
                $record->setBegin(new DateTime($from, $zone));
                $record->setEnd(new DateTime($to, $zone));
                $service->applyRoundings($record);
                $out['rounded'][] = ['settings' => $stored, 'times' => [$from, $to], 'result' => [$record->getBegin()->format('c'), $record->getEnd()->format('c'), $record->getDuration()]];
            }
        }
    }
}
echo json_encode($out, JSON_PRETTY_PRINT|JSON_UNESCAPED_SLASHES|JSON_THROW_ON_ERROR), "\n";
