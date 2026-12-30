<?php
// Records the order of the rows of the page with the times of a week, for the
// tests in tests/. Run it in the container image of Kimai:
// php record_quick_entry.php > quick_entry.json
require '/opt/kimai/vendor/autoload.php';
$long = [];
for ($i = 0; $i < 40; $i++) { $long[] = $i % 9 === 0 ? null : 'P' . ($i * 7 % 11); }
$out = [];
foreach ([[], ['a'], ['b', 'a'], ['a', 'a', 'a'], [null, 'a'], [null, null, 'b', 'a', null], ['a', 'B', 'ä', '', '10', '9'], $long] as $names) {
    $week = new App\Model\QuickEntryWeek(new DateTime('2026-03-02'));
    foreach ($names as $name) {
        $project = null;
        if ($name !== null) {
            $project = new App\Entity\Project();
            $project->setName($name);
        }
        $week->addRow(new App\Entity\User(), $project);
    }
    $first = $week->getRows();
    $week->setRows($first);
    $out[] = ['names' => $names, 'first' => array_keys($first), 'again' => array_keys($week->getRows())];
}
echo json_encode($out, JSON_PRETTY_PRINT|JSON_UNESCAPED_SLASHES|JSON_UNESCAPED_UNICODE|JSON_THROW_ON_ERROR), "\n";
