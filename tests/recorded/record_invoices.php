<?php
// Records the lines of invoices and texts with Markdown of Kimai, for the
// tests in tests/. Run it in the container image of Kimai:
// php record_invoices.php > invoices.json
require '/opt/kimai/vendor/autoload.php';
date_default_timezone_set('UTC');

use App\Entity\{Activity, Project, Timesheet, User};
use App\Invoice\{InvoiceItem, InvoiceModel};

/** An object with an id, as the database gives it. */
function entity(string $class, int $id): object
{
    $entity = new $class();
    (new ReflectionProperty($class, 'id'))->setValue($entity, $id);
    return $entity;
}
$users = $projects = $activities = [];
foreach ([1, 2] as $id) {
    $users[$id] = entity(User::class, $id);
    $projects[$id] = entity(Project::class, $id)->setName("Project $id");
    $activities[$id] = entity(Activity::class, $id)->setName("Activity $id");
}
$projects[2]->setInvoiceText('Text of the project');
$activities[2]->setInvoiceText('Text of the activity');
$lists = [
    'none' => [],
    'one' => [
        ['user' => 1, 'project' => 1, 'activity' => 1, 'begin' => '2026-03-02 08:00', 'end' => '2026-03-02 09:30', 'rate' => 150, 'internal' => 75.5, 'hourly' => 100, 'fixed' => null, 'description' => 'One'],
    ],
    'many' => [
        ['user' => 1, 'project' => 1, 'activity' => 1, 'begin' => '2026-03-03 08:00', 'end' => '2026-03-03 09:30', 'rate' => 150, 'internal' => 75.5, 'hourly' => 100, 'fixed' => null, 'description' => 'One'],
        ['user' => 2, 'project' => 1, 'activity' => 2, 'begin' => '2026-03-02 08:00', 'end' => '2026-03-02 08:20', 'rate' => 33.25, 'internal' => 33.25, 'hourly' => 99.75, 'fixed' => null, 'description' => ''],
        ['user' => 1, 'project' => 2, 'activity' => 1, 'begin' => '2026-03-09 08:00', 'end' => '2026-03-09 10:00', 'rate' => 500, 'internal' => 0, 'hourly' => null, 'fixed' => 500, 'description' => "Two\nlines"],
        ['user' => 2, 'project' => 2, 'activity' => 2, 'begin' => '2026-03-02 23:00', 'end' => '2026-03-03 01:00', 'rate' => 200, 'internal' => 200, 'hourly' => 100, 'fixed' => null, 'description' => '0'],
        ['user' => 1, 'project' => 1, 'activity' => 1, 'begin' => '2026-03-02 08:00', 'end' => '2026-03-02 09:00', 'rate' => 100, 'internal' => 50, 'hourly' => 100, 'fixed' => null, 'description' => 'Same rate'],
        ['user' => 1, 'project' => 1, 'activity' => 1, 'begin' => '2026-03-02 10:00', 'end' => '2026-03-02 11:00', 'rate' => 0, 'internal' => 0, 'hourly' => 0, 'fixed' => null, 'description' => 'Free'],
    ],
    'end_of_a_year' => [
        ['user' => 1, 'project' => 1, 'activity' => 1, 'begin' => '2025-12-29 08:00', 'end' => '2025-12-29 09:00', 'rate' => 100, 'internal' => 0, 'hourly' => 100, 'fixed' => null, 'description' => 'Monday'],
        ['user' => 1, 'project' => 1, 'activity' => 1, 'begin' => '2026-01-02 08:00', 'end' => '2026-01-02 09:00', 'rate' => 100, 'internal' => 0, 'hourly' => 100, 'fixed' => null, 'description' => 'Friday'],
        ['user' => 1, 'project' => 1, 'activity' => 1, 'begin' => '2025-01-02 08:00', 'end' => '2025-01-02 09:00', 'rate' => 100, 'internal' => 0, 'hourly' => 100, 'fixed' => null, 'description' => 'Year before'],
    ],
];
$out = ['calculators' => []];
$item = fn (InvoiceItem $item) => [
    'amount' => $item->getAmount(), 'rate' => $item->getRate(), 'internal' => $item->getInternalRate(),
    'fixed' => $item->getFixedRate(), 'hourly' => $item->getHourlyRate(), 'duration' => $item->getDuration(),
    'description' => $item->getDescription(), 'begin' => $item->getBegin()?->format('c'), 'end' => $item->getEnd()?->format('c'),
    'type' => $item->getType(), 'category' => $item->getCategory(),
];
foreach (['Default', 'Short', 'User', 'Activity', 'ActivityUser', 'Project', 'ProjectUser', 'ProjectActivity', 'Date', 'DateUser', 'Price', 'Weekly'] as $name) {
    foreach ($lists as $list => $records) {
        $entries = [];
        foreach ($records as $record) {
            $entry = new Timesheet();
            $entry->setUser($users[$record['user']])->setProject($projects[$record['project']])->setActivity($activities[$record['activity']]);
            $entry->setBegin(new DateTime($record['begin']))->setEnd(new DateTime($record['end']));
            $entry->setDuration($entry->getCalculatedDuration());
            $entry->setRate($record['rate']);
            $entry->setInternalRate($record['internal']);
            $entry->setHourlyRate($record['hourly']);
            $entry->setFixedRate($record['fixed']);
            $entry->setDescription($record['description']);
            $entries[] = $entry;
        }
        $class = "App\\Invoice\\Calculator\\{$name}InvoiceCalculator";
        if (!class_exists($class)) { $class = "App\\Invoice\\Calculator\\{$name}Calculator"; }
        $calculator = new $class();
        $model = (new ReflectionClass(InvoiceModel::class))->newInstanceWithoutConstructor();
        $model->addEntries($entries);
        $calculator->setModel($model);
        $lines = (new ReflectionMethod($calculator, 'calculateEntries'))->invoke($calculator);
        $out['calculators'][$calculator->getId()][$list] = array_map($item, $lines);
    }
}
$out['records'] = $lists;

$texts = [
    'words' => "**bold** *also* ~~gone~~ `code <b>`",
    'line_break' => "one\ntwo\n\nthree",
    'list' => "* one\n* two\n\ntext",
    'numbers' => "1. one\n2. two",
    'table' => "| a | b |\n|---|---|\n| 1 | 2 |",
    'link' => '[text](https://example.com/?a=1&b=2)',
    'link_with_a_title' => '[text](https://example.com "The title")',
    'address' => 'See https://example.com/a?b=1&c=2 now',
    'image' => '![logo](https://example.com/a.png)',
    'image_without_a_text' => '![](https://example.com/a.png)',
    'html' => "<script>alert(1)</script>",
    'html_in_a_line' => 'a <i>text</i>',
    'heading' => "# The first *title*!\n\ntext",
    'equal_headings' => "# Same\n\n## Same\n\n### Same",
    'number_of_a_task' => '#1234 is ready',
    'fence' => "```\n# no title\n<b>\n```",
    'quote' => '> text',
];
foreach ($texts as $name => $text) {
    $out['markdown'][$name] = ['text' => $text, 'html' => (new App\Utils\Markdown())->toHtml($text), 'full' => $name === 'number_of_a_task' ? null : (new App\Utils\Markdown())->withFullMarkdownSupport($text)];
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
