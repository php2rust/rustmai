<?php

/*
 * Writes the holidays of all calendars of Yasumi as JSON: the input of
 * `holidays.py`. Run it in the folder of Kimai.
 *
 *     php holidays.php FIRST_YEAR LAST_YEAR
 */

use Yasumi\SubstituteHoliday;
use Yasumi\Yasumi;

require 'vendor/autoload.php';

[, $first, $last] = $argv;
$patterns = [];
$names = [];
$name = static function (array $translations) use (&$names): int {
    $text = json_encode($translations, JSON_THROW_ON_ERROR | JSON_UNESCAPED_UNICODE);

    return $names[$text] ??= count($names);
};
$calendars = [];
foreach (Yasumi::getProviders() as $code => $provider) {
    $years = [];
    for ($year = (int) $first; $year <= (int) $last; $year++) {
        $holidays = [];
        try {
            foreach (Yasumi::createByISO3166_2($code, $year)->getHolidays() as $key => $holiday) {
                $of = null;
                if ($holiday instanceof SubstituteHoliday) {
                    $patterns = $holiday->substituteHolidayTranslations;
                    $substituted = $holiday->getSubstitutedHoliday();
                    $of = [$substituted->getKey(), $name($substituted->translations)];
                }
                $holidays[] = [$key, $holiday->format('Y-m-d'), $holiday->getType(), $name($holiday->translations), $of];
            }
        } catch (Exception $exception) {
            $holidays = null;
        }
        $years[$year] = $holidays;
    }
    $calendars[$code] = ['provider' => $provider, 'years' => $years];
}
echo json_encode([
    'locales' => Yasumi::getAvailableLocales(),
    'substitutes' => $patterns,
    'names' => array_map(static fn (string $text): mixed => json_decode($text), array_keys($names)),
    'calendars' => $calendars,
], JSON_THROW_ON_ERROR | JSON_UNESCAPED_UNICODE);
