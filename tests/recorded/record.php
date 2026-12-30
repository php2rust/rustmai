<?php
// Records what Kimai answers, for the tests in tests/. Run it in the container
// image of Kimai: php record.php > kimai.json
require '/opt/kimai/vendor/autoload.php';
$kernel = new App\Kernel('prod', false);
$kernel->boot();
$c = $kernel->getContainer();
$router = $c->get('router');
$settings = $c->getParameter('kimai.languages');
$locales = new App\Configuration\LocaleService($settings);
$out = [];
foreach (['en','en_GB','en_US','de','de_AT','de_LI','de_CH','de_XX','zh_Hant_TW','zh_Hant_HK','zh_Hans','zh_CN','zh','pt','pt_PT','pt_BR','nb','nb_NO','no','nn_NO','xx','xx_YY','fr_CA','sr_Latn','','EN'] as $l) {
    $out['nearest'][$l] = $locales->getNearestTranslationLocale($l);
}
$router->getContext()->setMethod('GET');
foreach (['/en/login','/de_CH/login','/en/homepage','/en/login/','/en','/','/login','/en/timesheet/','/en/timesheet','/en/timesheet/2','/en/admin/customer/','/en/wizard/intro','/api/version','/api/timesheets/5','/xx/login','/EN/login','/en/nope','/en/invoice/','/en/profile/admin/edit','/auth/2fa'] as $p) {
    try { $m = $router->match($p); ksort($m); $out['matches'][$p] = $m; }
    catch (Symfony\Component\Routing\Exception\ResourceNotFoundException) { $out['matches'][$p] = null; }
    catch (Symfony\Component\Routing\Exception\MethodNotAllowedException $e) { $out['matches'][$p] = ['allowed' => $e->getAllowedMethods()]; }
}
foreach ([['homepage',['_locale'=>'de']],['timesheet',['_locale'=>'pt_BR']],['timesheet_edit',['_locale'=>'en','id'=>5]],['security_check',['_locale'=>'en']],['user_profile',['_locale'=>'en','username'=>'a b/c']],['resetting_request',['_locale'=>'fr','x'=>'1 2']],['homepage',[]],['homepage',['_locale'=>'xx']],['nope',[]]] as [$n,$p]) {
    try { $u = $router->generate($n,$p); } catch (Exception $e) { $u = null; }
    $out['urls'][] = ['route'=>$n,'parameters'=>(object)$p,'url'=>$u];
}
echo json_encode($out, JSON_PRETTY_PRINT|JSON_UNESCAPED_SLASHES|JSON_UNESCAPED_UNICODE), "\n";
