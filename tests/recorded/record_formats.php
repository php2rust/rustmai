<?php
// Records dates, amounts, page links and locked periods of Kimai, for the
// tests in tests/. Run it in the container image of Kimai:
// php record_formats.php > formats.json
require '/opt/kimai/vendor/autoload.php';
date_default_timezone_set('UTC');
$kernel = new App\Kernel('prod', false);
$kernel->boot();
$locales = new App\Configuration\LocaleService($kernel->getContainer()->getParameter('kimai.languages'));
$out = [];
$date = new DateTime('2026-03-05 17:04:09');
foreach ($locales->getAllLocales() as $locale) {
    $formatter = new App\Utils\LocaleFormatter($locales, $locale);
    $out['dates'][$locale] = [$formatter->dateShort($date), $formatter->monthName($date), $formatter->monthName($date, true), $formatter->dayName($date, true)];
    $out['decimal_durations'][$locale] = array_map($formatter->durationDecimal(...), [5000, 123456789, 0]);
    foreach ([[1234567.895, 'EUR'], [-0.5, 'JPY'], [12, null]] as [$amount, $currency]) {
        $out['money'][$locale][] = [$formatter->money($amount, $currency), $formatter->money($amount, $currency, false)];
    }
}
foreach ([false, true] as $sunday) {
    $dates = new App\Timesheet\DateTimeFactory(new DateTimeZone('Europe/Berlin'), $sunday);
    foreach (['2025-12-28', '2025-12-31', '2026-01-01', '2026-03-28', '2026-03-29', '2026-03-30'] as $day) {
        $moment = new DateTime($day . ' 13:14:15', new DateTimeZone('Europe/Berlin'));
        $out['weeks'][$sunday ? 'sunday' : 'monday'][$day] = [
            $dates->getStartOfWeek($moment)->format('c'),
            $dates->getEndOfWeek($moment)->format('c'),
        ];
    }
}
$view = new App\Utils\PaginationView();
foreach ([[0, 50, 1], [50, 50, 1], [51, 50, 2], [51, 50, 9], [100, 10, 1], [100, 10, 5], [100, 10, 10], [200, 10, 6], [200, 10, 16], [200, 10, 15]] as [$total, $size, $page]) {
    $pager = new App\Utils\Pagination(new Pagerfanta\Adapter\FixedAdapter($total, []));
    $pager->setMaxPerPage($size);
    $pager->setCurrentPage($page);
    $out['pages']["$total/$size/$page"] = [
        'html' => $view->render($pager, fn (int $page) => "/list?page=$page&x", ['css_container_class' => 'pagination m-0']),
        'first' => $pager->getCurrentPageOffsetStart(),
        'last' => $pager->getCurrentPageOffsetEnd(),
    ];
}
$user = new App\Entity\User();
$user->setTimezone('Asia/Tokyo');
$periods = [
    'none' => [],
    'no_end' => ['start' => '2026-02-01'],
    'month' => ['start' => '2026-02-01', 'end' => '2026-02-28 23:59:59'],
    'grace' => ['start' => '2026-02-01', 'end' => '2026-02-28 23:59:59', 'grace' => '+5 days'],
    'zone' => ['start' => '2026-02-01', 'end' => '2026-02-28 23:59:59', 'zone' => 'America/New_York'],
    'list' => ['start' => '2026-01-01,2026-02-01', 'end' => '2026-02-10,2026-01-31'],
    'reversed' => ['start' => '2026-03-01', 'end' => '2026-02-01'],
    'invalid' => ['start' => 'no date', 'end' => '2026-02-28'],
    'invalid_grace' => ['start' => '2026-02-01', 'end' => '2026-02-28', 'grace' => 'nonsense'],
];
$names = ['start' => 'lockdown_period_start', 'end' => 'lockdown_period_end', 'grace' => 'lockdown_grace_period', 'zone' => 'lockdown_period_timezone'];
foreach ($periods as $name => $settings) {
    $stored = [];
    foreach ($settings as $key => $value) { $stored['timesheet.rules.' . $names[$key]] = $value; }
    $loader = new class($stored) implements App\Configuration\ConfigLoaderInterface {
        public function __construct(private array $stored) {}
        public function getConfigurations(): array { return $this->stored; }
    };
    $lockdown = new App\Timesheet\LockdownService(new App\Configuration\SystemConfiguration($loader, []));
    $answers = [];
    foreach (['2026-01-31 10:00:00', '2026-02-01 00:30:00', '2026-02-20 10:00:00', '2026-03-01 09:00:00', '2026-03-02 10:00:00'] as $begin) {
        foreach (['2026-02-25 10:00:00', '2026-03-03 10:00:00', '2026-03-20 10:00:00'] as $now) {
            $record = new App\Entity\Timesheet();
            $record->setUser($user);
            $record->setBegin(new DateTime($begin, new DateTimeZone('Asia/Tokyo')));
            $moment = new DateTime($now, new DateTimeZone('Asia/Tokyo'));
            $answers[] = [$begin, $now, $lockdown->isEditable($record, $moment), $lockdown->isEditable($record, $moment, true)];
        }
    }
    $out['lockdown'][] = ['settings' => (object) $stored, 'name' => $name, 'answers' => $answers];
}
$markdown = (new ReflectionClass(App\Twig\Runtime\MarkdownExtension::class))->newInstanceWithoutConstructor();
foreach (['', '0', 'one line', "one\ntwo", "one\r\ntwo", "\ntwo", str_repeat('x', 52), str_repeat('x', 53), str_repeat('long ', 20), 'short' . str_repeat(' ', 60) . "x\ny", str_repeat("line\n", 15)] as $text) {
    $out['comments'][] = [$text, $markdown->commentOneLiner($text), $markdown->commentOneLiner($text, false)];
}
// Markdown is off.
(new ReflectionProperty($markdown, 'markdownEnabled'))->setValue($markdown, false);
foreach (['', '0', "a <b>&\"'\r\ntwo\nthree\n\rfour\n\nfive", str_repeat('x', 101), str_repeat('x', 102), str_repeat('long ', 40)] as $text) {
    $out['html_comments'][] = [$text, $markdown->commentContent($text), $markdown->commentContent($text, false)];
}
foreach (['', '{cc,4}', 'C-{Y}{M}-{cc+10,5}', '{a}{b-3}{a}', '{a+2+3-1,3}', '{a+-4}', '{a+1-1}', '{a', 'a}{', '{}', '{x{y}', '{,3}', '{a,03}', '{a,x}', '{a+}', '{a+x}', '{a-}', '{a,-1}', 'ü{ü+1}', '{unknown,20}'] as $format) {
    $generator = new App\Utils\NumberGenerator($format, fn (string $original, string $name, int $increase) => $name === 'unknown' ? $original : $name . ':' . $increase);
    try {
        $out['numbers'][] = [$format, $generator->getNumber(), null];
    } catch (InvalidArgumentException $error) {
        $out['numbers'][] = [$format, null, $error->getMessage()];
    }
}
foreach ([null, '', 'Red|#ff0000', 'Red|#ff0000,,#00ff00,|#0000ff,Same|#ff0000,Gray|#d2d6de,Red|#aa0000', 'a|b|c,0|1,0,d'] as $colors) {
    $loader = new class($colors === null ? [] : ['theme.color_choices' => $colors]) implements App\Configuration\ConfigLoaderInterface {
        public function __construct(private array $stored) {}
        public function getConfigurations(): array { return $this->stored; }
    };
    $configuration = new App\Configuration\SystemConfiguration($loader, []);
    $list = [];
    foreach ($configuration->getThemeColors() as $name => $color) { $list[] = [(string) $name, $color]; }
    $out['colors'][] = [$colors ?? '', $list];
}
echo json_encode($out, JSON_PRETTY_PRINT|JSON_UNESCAPED_SLASHES|JSON_UNESCAPED_UNICODE|JSON_THROW_ON_ERROR), "\n";
