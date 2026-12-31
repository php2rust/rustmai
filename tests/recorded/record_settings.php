<?php
// Records the settings that Kimai makes from the files in tests/settings. Run
// it in the container image of Kimai, with this directory next to it:
// php record_settings.php settings > settings.json
require '/opt/kimai/vendor/autoload.php';
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\DependencyInjection\Exception\ExceptionInterface;
use Symfony\Component\Yaml\Yaml;
set_error_handler(static fn () => true);
$flags = Yaml::PARSE_CONSTANT | Yaml::PARSE_CUSTOM_TAGS;
$defaults = Yaml::parseFile('/opt/kimai/config/packages/kimai.yaml', $flags)['kimai'];
$out = [];
foreach (glob($argv[1] . '/*.yaml') as $file) {
    $container = new ContainerBuilder();
    $container->setParameter('kernel.project_dir', '/opt/kimai');
    $container->setParameter('kimai_locales', ['en']);
    $container->setParameter('kimai_translated_locales', ['en']);
    $container->setParameter('security.role_hierarchy.roles', []);
    try {
        (new App\DependencyInjection\AppExtension())->load([$defaults, Yaml::parseFile($file, $flags)['kimai'] ?? []], $container);
        $bag = $container->getParameterBag();
        $read = static fn (string $name) => $bag->unescapeValue($container->getParameter($name));
        $names = array_map(static fn (array $list) => array_keys(array_filter($list, static fn ($allowed) => $allowed === true)), $read('kimai.permissions'));
        array_walk($names, static function (array &$list) { sort($list); });
        $all = array_keys($read('kimai.permission_names'));
        sort($all);
        $result = ['values' => $read('kimai.config'), 'permissions' => $names, 'names' => $all, 'rates' => $read('kimai.timesheet.rates'), 'rounding' => array_keys($read('kimai.timesheet.rounding'))];
    } catch (\Exception $error) {
        $result = ['error' => $error->getMessage()];
    }
    $out[basename($file, '.yaml')] = $result;
}
// Of the other files, only what is different from the file without settings.
foreach ($out as $name => $result) {
    if ($name === 'empty' || isset($result['error'])) {
        continue;
    }
    foreach ($result as $part => $value) {
        if ($value === $out['empty'][$part]) {
            unset($out[$name][$part]);
        }
    }
    foreach ($result['values'] as $key => $value) {
        if (array_key_exists($key, $out['empty']['values']) && $out['empty']['values'][$key] === $value) {
            unset($out[$name]['values'][$key]);
        }
    }
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
