<?php
// Records the cells and the file names of exported lists of Kimai, for the
// tests in tests/. Run it in the container image of Kimai:
// php record_exports.php > exports.json
require '/opt/kimai/vendor/autoload.php';
date_default_timezone_set('UTC');

use App\Export\Package\CellFormatter as Format;

$out = [];
$names = ['Website', ' Größe & "Söhne"/GmbH? 100% ', '東京 Office', "a\tb\n c", '../../etc/passwd', 'Ångström & Söhne', '---', '_x_', 'naïve.café', 'Привет мир', '🙂', '', "O'Neil", "delete\x7f", 'a--b__c'];
foreach ($names as $name) {
    $out['names'][] = [$name, App\Utils\FileHelper::convertToAsciiFilename($name)];
}
$text = new Format\TextFormatter(true);
foreach (['', 'plain', '=1+1', '-1', '@x', '+1', "\tx", "\nx", "\rx", ' =1', 'Addde', 'dDe', "it's", '🙂'] as $value) {
    $out['texts'][] = [$value, $text->formatValue($value)];
}
foreach ([['x', 32767], ['x', 32768], ['ä', 32768], ['=', 32767]] as [$letter, $count]) {
    $long = $text->formatValue(str_repeat($letter, $count));
    $out['long_texts'][] = [$letter, $count, mb_strlen($long), mb_substr($long, 0, 4)];
}
$minutes = new Format\DurationPlainFormatter(false);
$seconds = new Format\DurationPlainFormatter(true);
$hours = new Format\DurationDecimalFormatter();
foreach ([0, 1, 59, 60, 3599, 3600, 5025, 86400, 360000, 1000000, -1, -59, -60, -3725] as $value) {
    $out['durations'][] = [$value, $minutes->formatValue($value), $seconds->formatValue($value), $hours->formatValue($value)];
}
$rate = new Format\RateFormatter();
foreach ([0, 0.005, 1.005, 12.345, -0.001, -1.005, 1234567.891, 99.995] as $value) {
    $out['rates'][] = [$value, $rate->formatValue($value)];
}
foreach ([',', ';'] as $separator) {
    $file = tempnam(sys_get_temp_dir(), 'csv');
    $options = new OpenSpout\Writer\CSV\Options();
    $options->SHOULD_ADD_BOM = false;
    $options->FIELD_DELIMITER = $separator;
    $writer = new OpenSpout\Writer\CSV\Writer($options);
    $writer->openToFile($file);
    $writer->addRow(OpenSpout\Common\Entity\Row::fromValues([null, 'a b', 'x,y', 'x;y', 'say "yes"', "two\r\nlines", 'back\\"slash', '', '0', 1.5, 0.0, 1234567.89, 100.0, true, false]));
    $writer->close();
    $out['csv'][$separator] = file_get_contents($file);
    unlink($file);
}
echo json_encode($out, JSON_PRETTY_PRINT|JSON_UNESCAPED_SLASHES|JSON_UNESCAPED_UNICODE|JSON_PRESERVE_ZERO_FRACTION|JSON_THROW_ON_ERROR), "\n";
