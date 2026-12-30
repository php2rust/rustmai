<?php

/*
 * Records the pictures that Kimai makes for QR codes, for `tests/qr_code.rs`:
 * the size of the picture, the margin, the size of a block and the blocks.
 *
 *     docker exec -i kimai-ref php < tests/recorded/record_qr_code.php > tests/recorded/qr_code.json
 */

require '/opt/kimai/vendor/autoload.php';

use Endroid\QrCode\Encoding\Encoding;
use Endroid\QrCode\ErrorCorrectionLevel\ErrorCorrectionLevelHigh;
use Endroid\QrCode\ErrorCorrectionLevel\ErrorCorrectionLevelMedium;
use Endroid\QrCode\Bacon\MatrixFactory;
use Endroid\QrCode\QrCode;

$app = '{"type":"kimai","version":1,"url":"https://time.example.com","token":"kimai_0123456789abcdef012345678"}';
$login = 'otpauth://totp/Rustmai%3Aworker?issuer=Rustmai&secret=ABCDEFGHIJKLMNOPQRSTUVWXYZ234567ABCDEFGHIJKLMNOPQRST';
$codes = [
    'app' => [$app, new ErrorCorrectionLevelMedium(), 300, 10],
    'login' => [$login, new ErrorCorrectionLevelHigh(), 200, 0],
    'digits' => ['31415926535897932384', new ErrorCorrectionLevelMedium(), 300, 10],
    'capitals' => ['HTTPS://EXAMPLE.COM/A 1', new ErrorCorrectionLevelMedium(), 300, 10],
    'accents' => ['Zoë Müller, 日本語', new ErrorCorrectionLevelMedium(), 300, 10],
    'long' => [str_repeat('The quick brown fox jumps over the lazy dog. ', 12), new ErrorCorrectionLevelMedium(), 300, 10],
    'too long for the size' => [str_repeat('a long text ', 90), new ErrorCorrectionLevelHigh(), 100, 0],
];

$recorded = [];
foreach ($codes as $name => [$text, $level, $size, $margin]) {
    $code = new QrCode($text, new Encoding('UTF-8'), $level, $size, $margin);
    $record = ['text' => $text, 'level' => (new ReflectionClass($level))->getShortName(), 'size' => $size, 'margin' => $margin];
    try {
        $matrix = (new MatrixFactory())->create($code);
        $rows = [];
        for ($row = 0; $row < $matrix->getBlockCount(); ++$row) {
            $rows[$row] = '';
            for ($column = 0; $column < $matrix->getBlockCount(); ++$column) {
                $rows[$row] .= $matrix->getBlockValue($row, $column);
            }
        }
        $record += [
            'width' => $matrix->getOuterSize(),
            'left' => $matrix->getMarginLeft(),
            'block' => $matrix->getBlockSize(),
            'rows' => $rows,
        ];
    } catch (\Exception $exception) {
        $record['error'] = $exception->getMessage();
    }
    $recorded[$name] = $record;
}

echo json_encode($recorded, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
