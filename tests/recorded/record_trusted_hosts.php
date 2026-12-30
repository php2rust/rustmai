<?php

/*
 * Records the pattern that Kimai makes of `TRUSTED_HOSTS`, for
 * `tests/trusted_hosts.rs`.
 *
 *     docker exec -i kimai-ref php < tests/recorded/record_trusted_hosts.php > tests/recorded/trusted_hosts.json
 */

require '/opt/kimai/vendor/autoload.php';

use App\Configuration\TrustedHostsEnvVarProcessor;

$values = [
    'nothing' => '',
    'spaces' => '  ',
    'a name' => 'time.example.com',
    'spaces around a name' => ' time.example.com ',
    'names' => 'localhost|127.0.0.1|time.example.com',
    'an IPv6 address' => 'localhost|[::1]',
    'spaces between names' => 'localhost | time.example.com',
    'tabs between names' => "^localhost\t|\t^time.example.com$",
    'both anchors' => '^time.example.com$',
    'the start of the text' => '\Atime.example.com\z',
    'the end of the text or line' => '\Atime.example.com\Z',
    'only the start' => '^time-example.com',
    'only the end' => 'time.example.com$',
    'the first name has an anchor' => '^localhost|time.example.com$',
    'the second name has an anchor' => 'localhost|^time.example.com$',
    'a regular expression' => '^time\.example\.com$',
    'a group' => '^(time\.example\.com|localhost)$',
    'one name and one expression' => '^localhost$|^time\.example\.com$',
    'a small anchor' => '\atime.example.com',
    'an empty name' => 'localhost||time.example.com',
    'brackets without an address' => '[]',
    'a letter that is not in an address' => '[::g]',
    'capital letters' => 'Time.EXAMPLE.com',
    'an underscore' => 'my_time.example.com',
    'letters of other languages' => 'zeit.exämple.com',
    'a line at the end' => "time.example.com\n",
];
$processor = new TrustedHostsEnvVarProcessor();
$patterns = [];
foreach ($values as $name => $value) {
    $pattern = $processor->getEnv('trusted_hosts', 'TRUSTED_HOSTS', fn () => $value);
    $patterns[$name] = ['value' => $value, 'pattern' => $pattern];
}
echo json_encode($patterns, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
