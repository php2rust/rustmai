<?php
// The identity provider of `compare/saml.py`. It runs in the container of
// Kimai, reads a task as JSON and prints the result as JSON.

use RobRichards\XMLSecLibs\XMLSecEnc;
use RobRichards\XMLSecLibs\XMLSecurityDSig;
use RobRichards\XMLSecLibs\XMLSecurityKey;

require '/opt/kimai/vendor/autoload.php';

function pair(string $name): array
{
    $key = openssl_pkey_new(['private_key_bits' => 2048, 'private_key_type' => OPENSSL_KEYTYPE_RSA]);
    $request = openssl_csr_new(['commonName' => $name], $key, ['digest_alg' => 'sha256']);
    openssl_x509_export(openssl_csr_sign($request, null, $key, 30, ['digest_alg' => 'sha256']), $certificate);
    openssl_pkey_export($key, $private);

    return ['certificate' => $certificate, 'key' => $private, 'fingerprint' => openssl_x509_fingerprint($certificate, 'sha256')];
}

function element(DOMDocument $document, string $name): DOMElement
{
    return $document->getElementsByTagNameNS('*', $name)->item(0);
}

function signElement(DOMDocument $document, array $step, array $keys): void
{
    $pair = $keys[$step['key'] ?? 'idp'];
    $key = new XMLSecurityKey($step['algorithm'] ?? XMLSecurityKey::RSA_SHA256, ['type' => 'private']);
    $key->loadKey($pair['key']);
    $canonical = $step['canonical'] ?? XMLSecurityDSig::EXC_C14N;
    $signature = new XMLSecurityDSig();
    $signature->setCanonicalMethod($canonical);
    $node = element($document, $step['sign']);
    $transforms = ['http://www.w3.org/2000/09/xmldsig#enveloped-signature', $canonical];
    $signature->addReference($node, $step['digest'] ?? XMLSecurityDSig::SHA256, $transforms, ['id_name' => 'ID', 'overwrite' => false]);
    $signature->sign($key);
    if (!($step['without_certificate'] ?? false)) {
        $signature->add509Cert($pair['certificate']);
    }
    $signature->insertSignature($node, $node->getElementsByTagNameNS('*', 'Issuer')->item(0)->nextSibling);
}

function encryptElement(DOMDocument $document, array $step, array $keys): void
{
    $node = element($document, $step['encrypt']);
    $secret = new XMLSecurityKey($step['algorithm'] ?? XMLSecurityKey::AES256_CBC);
    $secret->generateSessionKey();
    $public = new XMLSecurityKey($step['transport'] ?? XMLSecurityKey::RSA_OAEP_MGF1P, ['type' => 'public']);
    $public->loadKey($keys[$step['key'] ?? 'sp']['certificate'], false, true);
    $encryption = new XMLSecEnc();
    $encryption->type = XMLSecEnc::Element;
    $encryption->setNode($node);
    $encryption->encryptKey($public, $secret);
    $encrypted = $encryption->encryptNode($secret, false);
    // The library of Kimai drops these spaces from an encrypted assertion, and
    // refuses the signature after it.
    foreach (iterator_to_array((new DOMXPath($encrypted->ownerDocument))->query('.//text()[normalize-space() = ""]', $encrypted)) as $space) {
        $space->parentNode->removeChild($space);
    }
    $name = $step['encrypt'] === 'NameID' ? 'EncryptedID' : 'Encrypted' . $step['encrypt'];
    $holder = $document->createElementNS('urn:oasis:names:tc:SAML:2.0:assertion', 'saml:' . $name);
    $holder->appendChild($document->importNode($encrypted, true));
    $node->parentNode->replaceChild($holder, $node);
}

function message(array $case, array $keys): string
{
    $xml = $case['xml'];
    foreach ($case['steps'] as $step) {
        if (isset($step['replace'])) {
            $xml = str_replace($step['replace'], $step['by'], $xml);
            continue;
        }
        $document = new DOMDocument();
        $document->loadXML($xml);
        if (isset($step['sign'])) {
            signElement($document, $step, $keys);
        } else {
            encryptElement($document, $step, $keys);
        }
        // The library of Kimai changes this prefix in an encrypted assertion,
        // and refuses the signature after it.
        $xml = str_replace(['<dsig:', '</dsig:', 'xmlns:dsig='], ['<ds:', '</ds:', 'xmlns:ds='], $document->saveXML());
    }

    return base64_encode($xml);
}

const DIGESTS = [
    XMLSecurityKey::RSA_SHA1 => OPENSSL_ALGO_SHA1,
    XMLSecurityKey::RSA_SHA256 => OPENSSL_ALGO_SHA256,
    XMLSecurityKey::RSA_SHA512 => OPENSSL_ALGO_SHA512,
];

$task = json_decode(stream_get_contents(STDIN), true, 512, JSON_THROW_ON_ERROR);
$keys = $task['keys'] ?? [];
$result = match ($task['task']) {
    'keys' => array_combine($task['names'], array_map(pair(...), $task['names'])),
    'messages' => array_map(fn (array $case) => message($case, $keys), $task['cases']),
    'sign' => array_map(function (array $query) use ($keys) {
        openssl_sign($query['text'], $signature, $keys[$query['key']]['key'], DIGESTS[$query['algorithm']]);

        return base64_encode($signature);
    }, $task['queries']),
    'verify' => array_map(
        fn (array $query) => openssl_verify($query['text'], base64_decode($query['signature']), $keys['sp']['certificate'], DIGESTS[$query['algorithm']]) === 1,
        $task['queries']
    ),
    // The parts of an own message: decrypts the name and checks the signature.
    'metadata' => array_map(function (string $xml) use ($keys) {
        $document = new DOMDocument();
        $document->loadXML($xml);

        return OneLogin\Saml2\Utils::validateSign($document, $keys['sp']['certificate']);
    }, $task['documents']),
    'decrypt' => array_map(function (string $xml) use ($keys) {
        return OneLogin\Saml2\LogoutRequest::getNameId($xml, $keys['idp']['key']);
    }, $task['documents']),
};
echo json_encode($result, JSON_THROW_ON_ERROR);
