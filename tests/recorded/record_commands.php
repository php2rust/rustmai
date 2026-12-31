<?php
// Records the definitions of Kimai's commands and the results of its migrations, for the tests in tests/.
// Run it in the container image of Kimai: php record_commands.php > commands.json
require '/opt/kimai/vendor/autoload.php';

use Symfony\Bundle\FrameworkBundle\Console\Application;
use Symfony\Component\Console\Input\ArrayInput;
use Symfony\Component\Console\Output\BufferedOutput;

(new Symfony\Component\Dotenv\Dotenv())->bootEnv('/opt/kimai/.env');
$application = new Application(new App\Kernel('prod', false));
$application->setAutoExit(false);
$names = [
    'export:create', 'invoice:create', 'mail:test', 'timesheet:stop-all', 'user:activate', 'user:create',
    'user:deactivate', 'user:demote', 'user:list', 'user:login-link', 'user:password', 'user:promote', 'version',
];
$shared = array_flip(['help', 'quiet', 'silent', 'verbose', 'version', 'ansi', 'no-ansi', 'no-interaction', 'env', 'no-debug', 'profile']);
$out = [];
foreach ($names as $name) {
    $output = new BufferedOutput();
    $application->run(new ArrayInput(['command' => 'help', 'command_name' => "kimai:$name", '--format' => 'json']), $output);
    $help = json_decode($output->fetch(), true, 512, JSON_THROW_ON_ERROR);
    $out['commands'][$name] = [
        'description' => $help['description'],
        'arguments' => array_values($help['definition']['arguments']),
        'options' => array_values(array_diff_key($help['definition']['options'], $shared)),
    ];
}
$call = function (string $version, string $method, string $value) {
    $class = "DoctrineMigrations\\$version";
    class_exists($class, false) || require "/opt/kimai/migrations/$version.php";
    try {
        return (new ReflectionMethod($class, $method))->invoke(null, $value);
    } catch (JsonException) {
        return 'error';
    }
};
$roles = [
    'one role' => 'a:1:{i:0;s:16:"ROLE_SUPER_ADMIN";}', 'no role' => 'a:0:{}', 'the same role' => 'a:2:{i:0;s:1:"A";i:4;s:1:"A";}',
    'names as keys' => 'a:1:{s:1:"x";s:1:"A";}', 'slash and umlaut' => 'a:1:{i:0;s:3:"/Ä";}', 'JSON' => '["B","A","B"]',
    'JSON object' => '{"x":"A"}', 'JSON text' => '"A"', 'number' => 'a:1:{i:0;i:5;}', 'null' => 'a:2:{i:0;N;i:1;s:1:"A";}',
    'list in a list' => 'a:1:{i:0;a:0:{}}', 'object' => 'O:8:"stdClass":0:{}', 'text' => 's:1:"A";', 'empty' => '',
    'broken' => 'a:1:{i:0;s:9:"A";}', 'empty name' => 'a:1:{i:0;s:0:"";}', 'digits' => 'a:2:{i:0;s:1:"1";i:1;s:2:"01";}',
    'not UTF-8' => "a:1:{i:0;s:1:\"\xff\";}",
];
foreach ($roles as $name => $stored) {
    $out['roles'][$name] = ['stored' => base64_encode($stored), 'json' => $call('Version20261025120000', 'convertToJson', $stored)];
}
foreach (['de', 'de_AT', 'xx', 'xx_DE', 'pt_AO', 'zh_CN', 'zh', 'nb', 'no_NO', '', 'fr-FR', 'DE', 'deu_DE', '_de'] as $locale) {
    $out['languages'][$locale] = $call('Version20260917080000', 'getNearestTranslationLocale', $locale);
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR), "\n";
