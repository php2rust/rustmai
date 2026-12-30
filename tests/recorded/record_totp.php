<?php

/*
 * Records which codes of an authenticator app Kimai accepts, and the address
 * that the app reads, for `tests/totp.rs`.
 *
 *     docker exec -i kimai-ref php < tests/recorded/record_totp.php > tests/recorded/totp.json
 */

require '/opt/kimai/vendor/autoload.php';

use OTPHP\TOTP;
use ParagonIE\ConstantTime\Base32;
use Psr\Clock\ClockInterface;

const LEEWAY = 29;

$clock = new class implements ClockInterface {
    public function now(): DateTimeImmutable
    {
        return new DateTimeImmutable('@0');
    }
};
$time = 1767052815; // 15 seconds after the start of a period
$secret = Base32::encodeUpperUnpadded(str_repeat('0123456789abcdef', 2));
$at = static fn (int $moment): string => TOTP::create($secret, clock: $clock)->at($moment);

$codes = [
    'now' => [$secret, $at($time), $time],
    'with spaces' => [$secret, ' ' . substr($at($time), 0, 3) . " \t" . substr($at($time), 3) . "\n", $time],
    'a no-break space' => [$secret, substr($at($time), 0, 3) . "\u{a0}" . substr($at($time), 3), $time],
    'one period before' => [$secret, $at($time - 30), $time],
    'one period after' => [$secret, $at($time + 30), $time],
    'two periods before' => [$secret, $at($time - 60), $time],
    'two periods after' => [$secret, $at($time + 60), $time],
    'the period before, first second' => [$secret, $at($time - 30), $time - 15],
    'the period before, last second' => [$secret, $at($time - 30), $time + 14],
    'the period after, first second' => [$secret, $at($time + 30), $time - 15],
    'the period after, last second' => [$secret, $at($time + 30), $time + 14],
    'a small secret' => [strtolower($secret), $at($time), $time],
    'a secret with padding' => [$secret . '====', $at($time), $time],
    'too short' => [$secret, substr($at($time), 1), $time],
    'too long' => [$secret, $at($time) . '0', $time],
    'no digits' => [$secret, 'abcdef', $time],
    'nothing' => [$secret, '', $time],
    'only spaces' => [$secret, '   ', $time],
    'not Base32' => ['01890189', '000000', $time],
];

$recorded = ['codes' => [], 'addresses' => []];
foreach ($codes as $name => [$key, $code, $moment]) {
    $record = ['secret' => $key, 'code' => $code, 'time' => $moment];
    try {
        // `TotpAuthenticator::checkCode()`
        $text = preg_replace('/\s+/', '', $code) ?? $code;
        $record['valid'] = $text !== '' && TOTP::create($key, clock: $clock)->verify($text, $moment, LEEWAY);
    } catch (\Throwable $exception) {
        $record['error'] = $exception->getMessage();
    }
    $recorded['codes'][$name] = $record;
}

foreach (['worker', 'Zoë Müller', 'worker@example.com', "it's+me/~!*()", 'a:b', 'a%3Ab'] as $user) {
    $record = ['user' => $user];
    try {
        $code = TOTP::create($secret, clock: $clock);
        $code->setLabel($user);
        $code->setIssuer('Rustmai');
        $record['address'] = $code->getProvisioningUri();
    } catch (\Throwable $exception) {
        $record['error'] = $exception->getMessage();
    }
    $recorded['addresses'][] = $record;
}
$recorded['secret'] = $secret;

echo json_encode($recorded, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
