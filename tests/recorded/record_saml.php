<?php
// Records what php-saml makes of settings, times and messages. Run it in the
// container image of Kimai: php record_saml.php > saml.json
// The key of the identity provider is new each time and is not in the file.
require '/opt/kimai/vendor/autoload.php';
use OneLogin\Saml2\AuthnRequest;
use OneLogin\Saml2\LogoutRequest;
use OneLogin\Saml2\Response;
use OneLogin\Saml2\Settings;
use OneLogin\Saml2\Utils;
use RobRichards\XMLSecLibs\XMLSecurityDSig;
use RobRichards\XMLSecLibs\XMLSecurityKey;

function pair(): array
{
    $key = openssl_pkey_new(['private_key_bits' => 2048, 'private_key_type' => OPENSSL_KEYTYPE_RSA]);
    $request = openssl_csr_new(['commonName' => 'idp.example.com'], $key, ['digest_alg' => 'sha256']);
    openssl_x509_export(openssl_csr_sign($request, null, $key, 30, ['digest_alg' => 'sha256']), $certificate);
    openssl_pkey_export($key, $private);

    return [$private, $certificate];
}

[$private, $certificate] = pair();
[$wrong] = pair();
$connection = [
    'strict' => true,
    'baseurl' => 'https://time.example.com/auth/saml/',
    'idp' => ['entityId' => 'https://idp.example.com', 'singleSignOnService' => ['url' => 'https://idp.example.com/sso'], 'x509cert' => $certificate],
    'sp' => ['entityId' => 'https://time.example.com/auth/saml/metadata', 'assertionConsumerService' => ['url' => 'https://time.example.com/auth/saml/acs']],
];
$_SERVER = ['HTTP_HOST' => 'time.example.com', 'HTTPS' => 'on', 'REQUEST_URI' => '/auth/saml/acs', 'SCRIPT_NAME' => '/index.php'] + $_SERVER;
$result = ['now' => time()];

// The times.
foreach (['2026-01-02T03:04:05Z', '2026-01-02T03:04:05.123Z', '2026-01-02T03:04:05', '2026-01-02T03:04:05+01:00', '2026-02-30T00:00:00Z', '2026-01-02', '', '2024-02-29T23:59:59Z', '1969-12-31T23:59:59Z', '2026-01-02t03:04:05Z', ' 2026-01-02T03:04:05Z', '2026-01-02T25:04:05Z'] as $text) {
    try {
        $time = ['time' => Utils::parseSAML2Time($text)];
    } catch (Exception $error) {
        $time = ['error' => $error->getMessage()];
    }
    $result['times'][] = ['text' => $text] + $time;
}

// The settings that php-saml refuses, and what it makes of the others.
$settings = [
    'usual' => [],
    'nothing' => null,
    'no provider' => ['idp' => null],
    'no certificate' => ['idp' => ['entityId' => 'x', 'singleSignOnService' => ['url' => 'https://idp.example.com/sso']]],
    'wrong addresses' => ['idp' => ['singleSignOnService' => ['url' => 'x'], 'singleLogoutService' => ['url' => 'y']] + $connection['idp']],
    'no address' => ['sp' => ['entityId' => '']],
    'signs without a key' => ['security' => ['authnRequestsSigned' => true]],
    'encrypts without a certificate' => ['idp' => ['x509cert' => null, 'certFingerprint' => 'AB:CD'] + $connection['idp'], 'security' => ['nameIdEncrypted' => true]],
    'contacts' => [
        'contactPerson' => ['technical' => ['givenName' => 'T "x"', 'emailAddress' => 't@example.com'], 'support' => ['givenName' => 'S', 'emailAddress' => 's@example.com']],
        'organization' => ['en' => ['name' => "O'N", 'displayname' => 'Ö & P', 'url' => 'https://example.com']],
    ],
    'wrong contacts' => ['contactPerson' => ['other' => ['givenName' => 'T']], 'organization' => ['en' => ['name' => 'x']]],
    'attributes' => ['sp' => $connection['sp'] + [
        'singleLogoutService' => ['url' => 'https://time.example.com/auth/saml/logout'], 'NameIDFormat' => 'urn:oasis:names:tc:SAML:1.1:nameid-format:emailAddress', 'x509cert' => $certificate,
        'attributeConsumingService' => ['serviceName' => 'A <b>', 'serviceDescription' => 'd & e', 'requestedAttributes' => [['name' => 'mail', 'isRequired' => true, 'friendlyName' => 'M'], ['name' => 'x']]],
    ], 'security' => ['wantAssertionsEncrypted' => false]],
    'wrong attributes' => ['sp' => $connection['sp'] + ['attributeConsumingService' => ['serviceName' => '', 'requestedAttributes' => [['name' => 'x', 'isRequired' => true]]]]],
    'context' => ['security' => ['requestedAuthnContext' => ['urn:a', 'urn:b']]],
    'no context' => ['security' => ['requestedAuthnContext' => false]],
];
$normal = static fn (string $xml) => preg_replace('/(ID|IssueInstant|validUntil)="[^"]*"/', '$1=""', $xml);
foreach ($settings as $name => $changes) {
    $values = $changes === null ? [] : array_filter(array_replace($connection, $changes));
    try {
        $made = new Settings($values);
        $answer = [
            'metadata' => $normal($made->getSPMetadata()),
            'request' => $normal((new AuthnRequest($made))->getXML()),
            'logout' => $normal((new LogoutRequest($made, null, 'a & b', '<1>'))->getXML()),
        ];
    } catch (Exception $error) {
        $answer = ['error' => $error->getMessage()];
    }
    $result['settings'][$name] = ['settings' => $values] + $answer;
}

// The messages. They are valid for a long time.
$message = static fn (string $name = 'ada', string $id = '_a', string $end = '2100-01-01T00:00:00Z') => '<samlp:Response xmlns:samlp="urn:oasis:names:tc:SAML:2.0:protocol" xmlns:saml="urn:oasis:names:tc:SAML:2.0:assertion" ID="_r" Version="2.0" IssueInstant="2026-01-01T00:00:00Z" Destination="https://time.example.com/auth/saml/acs"><saml:Issuer>https://idp.example.com</saml:Issuer><samlp:Status><samlp:StatusCode Value="urn:oasis:names:tc:SAML:2.0:status:Success"/></samlp:Status>'
    . assertion($name, $id, $end) . '</samlp:Response>';
function assertion(string $name, string $id, string $end = '2100-01-01T00:00:00Z'): string
{
    return '<saml:Assertion xmlns:saml="urn:oasis:names:tc:SAML:2.0:assertion" ID="' . $id . '" Version="2.0" IssueInstant="2026-01-01T00:00:00Z"><saml:Issuer>https://idp.example.com</saml:Issuer><saml:Subject><saml:NameID>' . $name . '</saml:NameID><saml:SubjectConfirmation Method="urn:oasis:names:tc:SAML:2.0:cm:bearer"><saml:SubjectConfirmationData NotOnOrAfter="' . $end . '" Recipient="https://time.example.com/auth/saml/acs"/></saml:SubjectConfirmation></saml:Subject><saml:Conditions NotBefore="2026-01-01T00:00:00Z" NotOnOrAfter="' . $end . '"><saml:AudienceRestriction><saml:Audience>https://time.example.com/auth/saml/metadata</saml:Audience></saml:AudienceRestriction></saml:Conditions><saml:AuthnStatement AuthnInstant="2026-01-01T00:00:00Z" SessionIndex="_s"><saml:AuthnContext><saml:AuthnContextClassRef>urn:oasis:names:tc:SAML:2.0:ac:classes:Password</saml:AuthnContextClassRef></saml:AuthnContext></saml:AuthnStatement><saml:AttributeStatement><saml:Attribute Name="Roles"><saml:AttributeValue>Admins</saml:AttributeValue><saml:AttributeValue>A &amp; B</saml:AttributeValue></saml:Attribute></saml:AttributeStatement></saml:Assertion>';
}
function signed(string $xml, string $key, string $element = 'Assertion'): string
{
    $document = new DOMDocument();
    $document->loadXML($xml);
    $node = $document->getElementsByTagNameNS('*', $element)->item(0);
    $security = new XMLSecurityKey(XMLSecurityKey::RSA_SHA256, ['type' => 'private']);
    $security->loadKey($key);
    $signature = new XMLSecurityDSig();
    $signature->setCanonicalMethod(XMLSecurityDSig::EXC_C14N);
    $signature->addReference($node, XMLSecurityDSig::SHA256, ['http://www.w3.org/2000/09/xmldsig#enveloped-signature', XMLSecurityDSig::EXC_C14N], ['id_name' => 'ID', 'overwrite' => false]);
    $signature->sign($security);
    $signature->insertSignature($node, $node->getElementsByTagNameNS('*', 'Issuer')->item(0)->nextSibling);

    return $document->saveXML();
}
$good = signed($message(), $private);
$old = substr($good, strpos($good, '<saml:Assertion'));
$old = substr($old, 0, strpos($old, '</saml:Assertion>') + 17);
$evil = assertion('boss', '_evil');
preg_match('~<ds:Signature.*</ds:Signature>~s', $old, $found);
$wrapper = str_replace('</ds:Signature>', '<ds:Object>' . $old . '</ds:Object></ds:Signature>', $found[0]);
$messages = [
    'signed assertion' => $good,
    'signed message' => signed($message(), $private, 'Response'),
    'both signed' => signed($good, $private, 'Response'),
    'comment in the name' => str_replace('>ada<', '>a<!-- x -->da<', $good),
    'no signature' => $message(),
    'key of another provider' => signed($message(), $wrong),
    'changed name' => str_replace('>ada<', '>boss<', $good),
    'changed role' => str_replace('Admins', 'Owners', $good),
    // The signed assertion is in the message, but another one names the user.
    'other assertion first' => str_replace('<saml:Assertion', $evil . '<saml:Assertion', $good),
    'other assertion last' => str_replace('</samlp:Response>', $evil . '</samlp:Response>', $good),
    'signed assertion in an extension' => str_replace([$old, '<samlp:Status>'], [$evil, '<samlp:Extensions>' . $old . '</samlp:Extensions><samlp:Status>'], $good),
    'signed assertion in the signature' => str_replace($old, str_replace('</saml:Issuer>', '</saml:Issuer>' . $wrapper, $evil), $good),
    'same id two times' => str_replace('</samlp:Response>', assertion('boss', '_a') . '</samlp:Response>', $good),
    'expired' => signed($message(end: '2026-01-02T00:00:00Z'), $private),
    'entity' => '<!DOCTYPE a [<!ENTITY b "boss">]>' . substr($good, strpos($good, "\n") + 1),
    'not XML' => 'abc',
];
$made = new Settings($connection);
foreach ($messages as $name => $xml) {
    try {
        $response = new Response($made, base64_encode($xml));
        $answer = $response->isValid()
            ? ['name' => $response->getNameId(), 'attributes' => $response->getAttributes(), 'session' => $response->getSessionIndex(), 'id' => $response->getId(), 'assertion' => $response->getAssertionId(), 'end' => $response->getAssertionNotOnOrAfter()]
            : ['error' => $response->getErrorException()->getMessage()];
    } catch (Exception $error) {
        $answer = ['error' => $error->getMessage()];
    }
    $result['messages'][$name] = ['message' => base64_encode($xml)] + $answer;
}
$result['connection'] = $connection;
echo json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR), "\n";
