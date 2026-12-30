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
// The workbook with all properties of the entities.
$formatter = new App\Export\Spreadsheet\CellFormatter\StringFormatter();
foreach (['plain', '', 'two words', '東京', 'ｆｕｌｌ', "e\u{301}", '🙂', "one\nthe second line", "a\r\nb", '=1+1', '+49 30', '-', '0', '00', '0012', '0.5', '.5', '5.', '.', '1.50', '-1', '1e5', '1E+05', '1e400', '0e3', '1.2.3', '1 000', '999999999999999', '1000000000000000', '12345678901234567.5', 'e5', 'DE', 'true', '12345.678', '-1234567.891', '0.1', '1e-7', '1.5e15'] as $text) {
    foreach ([1, 2] as $row) {
        $workbook = new PhpOffice\PhpSpreadsheet\Spreadsheet();
        $sheet = $workbook->getActiveSheet();
        $formatter->setFormattedValue($sheet, 1, $row, $text);
        $sheet->setAutoFilter('A1:A1');
        $sheet->getColumnDimension('A')->setAutoSize(true);
        $sheet->calculateColumnWidths();
        $cell = $sheet->getCell('A' . $row);
        $widths[$row] = $text === '' ? null : $sheet->getColumnDimension('A')->getWidth();
    }
    $out['entity_cells'][] = [$text, $cell->getDataType(), $cell->getValue(), $widths[1], $widths[2]];
}
foreach (['customer' => App\Entity\Customer::class, 'project' => App\Entity\Project::class, 'activity' => App\Entity\Activity::class, 'user' => App\Entity\User::class] as $name => $class) {
    foreach ((new App\Export\Spreadsheet\Extractor\AnnotationExtractor())->extract($class) as $column) {
        $out["{$name}_columns"][] = [$column->getLabel(), $column->getType(), $column->getPermissions(), $column->getTranslationDomain()];
    }
}
foreach (['2026-03-15 00:00:00 UTC', '2026-03-29 00:00:00 Europe/Berlin', '2026-06-30 12:00:00 America/New_York', '1970-01-01 00:00:00 Asia/Tokyo', '2099-12-31 23:59:59 UTC'] as $text) {
    $date = new DateTime($text);
    $out['dates'][] = [$text, (float) PhpOffice\PhpSpreadsheet\Shared\Date::PHPToExcel($date), $date->format('Y-m-d')];
}
// The table of a report.
$html = '<html><body><table><thead><tr><th>Name</th><th><strong>Sum</strong></th><th>&nbsp;</th><th></th></tr></thead><tbody>'
    . "<tr>\n<td>\n    Two   words\n  </td><td>1.50</td><td>007</td><td>1,234.50</td></tr>"
    . '<tr><td><strong>12</strong></td><td>a<br>b</td><td><span>x</span> <b>y</b></td><td> <a href="#">Ümläut 東京 🙂</a> </td></tr>'
    . '<tr><td>-3</td><td>0</td><td>1e5</td><td>&lt;b&gt; &amp; "q"</td></tr></tbody></table></body></html>';
$sheet = (new PhpOffice\PhpSpreadsheet\Reader\Html())->loadFromString($html)->getActiveSheet();
$rows = [];
foreach ($sheet->getRowIterator() as $row) {
    $cells = [];
    foreach ($row->getCellIterator() as $cell) {
        $value = $cell->getValue();
        $cells[] = [is_int($value) ? (float) $value : $value, $cell->getStyle()->getFont()->getBold()];
    }
    $rows[] = $cells;
}
$out['reports'][] = [$html, $rows];
// The formats of amounts in the reports about projects.
$exporter = (new ReflectionClass(App\Reporting\ProjectDateRange\ProjectDateRangeExporter::class))->newInstanceWithoutConstructor();
$format = new ReflectionMethod($exporter, 'getMoneyFormat');
foreach ([null, '', 'EUR', 'jpy', 'E1U"', '€', 'ÄBC'] as $currency) {
    $out['money_formats'][] = [$currency, $format->invoke($exporter, $currency)];
}
echo json_encode($out, JSON_PRETTY_PRINT|JSON_UNESCAPED_SLASHES|JSON_UNESCAPED_UNICODE|JSON_PRESERVE_ZERO_FRACTION|JSON_THROW_ON_ERROR), "\n";
