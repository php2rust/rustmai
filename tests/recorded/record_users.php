<?php

/*
 * Records a new user after calls of the methods that change it:
 *
 *     docker exec -i kimai-ref php < tests/recorded/record_users.php > tests/recorded/users.json
 */

require '/opt/kimai/vendor/autoload.php';

use App\Entity\User;

date_default_timezone_set('UTC');

$cases = [
    'new' => [],
    'roles' => [['addRole', 'role_teamlead'], ['addRole', 'ROLE_USER'], ['addRole', 'ROLE_ADMIN'], ['addRole', 'ROLE_ADMIN']],
    'removed_role' => [['setRoles', ['ROLE_TEAMLEAD', 'ROLE_ADMIN', 'ROLE_WRITERS']], ['removeRole', 'ROLE_ADMIN'], ['removeRole', 'ROLE_NONE']],
    'other_roles' => [['addRole', 'ROLE_TEAMLEAD'], ['setRoles', ['role_admin', 'ROLE_USER', 'ROLE_ADMIN']]],
    'language' => [['setLanguage', 'de']],
    'language_and_locale' => [['setLanguage', 'de'], ['setLocale', 'de_AT'], ['setTimezone', 'Asia/Tokyo']],
    'no_language' => [['setLanguage', 'de'], ['setLanguage', null], ['setLocale', null], ['setTimezone', null]],
    'password_reset' => [['setEnabled', true], ['setRequiresPasswordReset', true]],
    'password_reset_done' => [['setEnabled', true], ['setRequiresPasswordReset', true], ['setRequiresPasswordReset', false]],
    'password_reset_not_active' => [['setEnabled', false], ['setRequiresPasswordReset', true]],
    'long_texts' => [['setAlias', str_repeat('ä', 70)], ['setTitle', str_repeat('東', 70)], ['setAccountNumber', str_repeat('n', 70)]],
    'no_texts' => [['setAlias', null], ['setTitle', null], ['setAccountNumber', null]],
];

$users = [];
foreach ($cases as $name => $calls) {
    $user = new User();
    foreach ($calls as [$method, $argument]) {
        $user->$method($argument);
    }
    $getters = ['getRoles', 'getLanguage', 'getLocale', 'getTimezone', 'requiresPasswordReset', 'getAlias', 'getTitle', 'getAccountNumber'];
    $values = array_map(fn (string $getter) => $user->$getter(), $getters);
    $preferences = array_map(fn ($preference) => [$preference->getName(), $preference->getValue()], $user->getPreferences()->toArray());
    $users[$name] = ['calls' => $calls, 'values' => array_combine($getters, $values), 'preferences' => $preferences];
}

echo json_encode($users, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR), "\n";
