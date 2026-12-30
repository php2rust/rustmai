<?php
// Records which requests use the firewall of Kimai's API, for the tests in
// tests/. Run it in the container image of Kimai: php record_api.php > api.json
require '/opt/kimai/vendor/autoload.php';

use Symfony\Component\HttpFoundation\Request;

$cases = [
    'api' => ['/api/version', []],
    'no slash' => ['/api', []],
    'page' => ['/en/timesheet/', []],
    'page with a token' => ['/en/timesheet/', ['Authorization' => 'Bearer x']],
    'documentation' => ['/api/doc', []],
    'documentation with a token' => ['/api/doc.json', ['Authorization' => 'Bearer x']],
    'encoded' => ['/%61pi/version', []],
    'encoded slash' => ['/api%2Fversion', []],
    'encoded documentation' => ['/api/%64oc', []],
    'other case' => ['/API/version', []],
    'query' => ['/en?next=/api/version', []],
    'token' => ['/api/version', ['Authorization' => 'Bearer x']],
    'old token' => ['/api/version', ['X-AUTH-USER' => 'a', 'X-AUTH-TOKEN' => 'b']],
];
$matcher = new App\API\Authentication\ApiRequestMatcher();
$out = [];
foreach ($cases as $name => [$uri, $headers]) {
    $request = Request::create($uri);
    $request->headers->add($headers);
    $out['firewall'][$name] = ['uri' => $uri, 'headers' => (object) $headers, 'matches' => $matcher->matches($request)];
}
$date = new Symfony\Component\Validator\Constraints\DateTime(format: 'Y-m-d\TH:i:s');
$dateOrDay = new Symfony\Component\Validator\Constraints\AtLeastOneOf(constraints: [$date, new Symfony\Component\Validator\Constraints\DateTime(format: 'Y-m-d')]);
$rules = ['any' => null, 'digits' => '\d+', 'digits or all' => '\d+|all', 'one of' => 'ASC|DESC', 'date' => [$date], 'date or day' => [$dateOrDay]];
$texts = ['', '0', '12', '-1', '1.5', ' 1', "12\n", "12\n\n", '٣', 'all', 'All', 'all1', 'ASC', 'asc', "ASC\n", 'ASC|DESC', '2026-03-01T08:00:00', '2026-02-31T08:00:00', '2026-03-01', '2026-02-31', '2026-3-1', '2026-03-01T08:00', '2026-3-1T8:0:0', '2026-03-01T24:00:00', "2026-03-01T08:00:00\n"];
$validator = Symfony\Component\Validator\Validation::createValidator();
foreach ($rules as $rule => $requirements) {
    $constraints = (new FOS\RestBundle\Controller\Annotations\QueryParam(name: 'a', requirements: $requirements, strict: true, nullable: true))->getConstraints();
    $isValid = fn ($text) => count($validator->validate($text, $constraints)) === 0;
    $out['rules'][$rule] = ['texts' => $texts, 'accepted' => array_values(array_filter($texts, $isValid))];
}
echo json_encode($out, JSON_PRETTY_PRINT|JSON_UNESCAPED_SLASHES|JSON_THROW_ON_ERROR), "\n";
