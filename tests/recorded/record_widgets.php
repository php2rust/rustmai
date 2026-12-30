<?php
// Records the fixed properties of the boxes of the dashboard, for the tests in
// tests/. Run it in the container image of Kimai:
// php record_widgets.php > widgets.json
require '/opt/kimai/vendor/autoload.php';
$out = [];
foreach (glob('/opt/kimai/src/Widget/Type/*.php') as $file) {
    $class = new ReflectionClass('App\\Widget\\Type\\' . basename($file, '.php'));
    if ($class->isAbstract()) {
        continue;
    }
    $widget = $class->newInstanceWithoutConstructor();
    $out[$widget->getId()] = [
        'title' => $widget->getTitle(),
        'width' => $widget->getWidth(),
        'height' => $widget->getHeight(),
        'internal' => $widget->isInternal(),
        'permissions' => $widget->getPermissions(),
        'template' => $widget->getTemplateName(),
    ];
}
ksort($out, SORT_STRING);
echo json_encode($out, JSON_PRETTY_PRINT|JSON_UNESCAPED_SLASHES|JSON_THROW_ON_ERROR), "\n";
