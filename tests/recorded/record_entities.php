<?php
// Records the mapping of Kimai's entities and the queries of its lists, for the tests in tests/. It needs no database. Run it in the
// container image of Kimai: php record_entities.php > entities.json
putenv('DATABASE_URL=mysql://user:password@localhost/kimai?serverVersion=8.0.36');
$_SERVER['DATABASE_URL'] = $_ENV['DATABASE_URL'] = getenv('DATABASE_URL');
require '/opt/kimai/vendor/autoload.php';

use App\Entity\{Activity, Customer, Project, Tag, Team, Timesheet, User};
use App\Repository\Query\{ActivityQuery, CustomerQuery, ProjectQuery, TagQuery, TeamQuery, TimesheetQuery};
use App\Repository\TimesheetRepository;
use App\Utils\SearchTerm;

$kernel = new App\Kernel('prod', false);
$kernel->boot();
$em = $kernel->getContainer()->get('doctrine')->getManager();
$out = [];
foreach (['User', 'UserPreference', 'Timesheet', 'TimesheetMeta', 'Project', 'ProjectMeta', 'Activity', 'ActivityMeta', 'Customer', 'CustomerMeta', 'CustomerComment', 'CustomerRate', 'ProjectComment', 'ProjectRate', 'ActivityRate', 'Tag', 'Team', 'TeamMember', 'Invoice', 'InvoiceMeta', 'InvoiceTemplate', 'InvoiceTemplateMeta', 'ExportTemplate'] as $name) {
    $metadata = $em->getClassMetadata('App\\Entity\\' . $name);
    $fields = [];
    foreach ($metadata->fieldMappings as $field => $mapping) {
        $fields[$field] = $mapping['columnName'] . ' ' . $mapping['type'] . (($mapping['nullable'] ?? false) ? ' null' : '') . (isset($mapping['length']) ? ' ' . $mapping['length'] : '');
    }
    $associations = [];
    foreach ($metadata->associationMappings as $field => $mapping) {
        $associations[$field] = $mapping['targetEntity'];
    }
    $out['entities'][$name] = ['fields' => $fields, 'associations' => $associations, 'sql' => $em->createQuery("SELECT e FROM App\\Entity\\$name e")->getSQL()];
}

/** An object with an id, as the database gives it. */
function entity(string $class, int $id): object
{
    $entity = in_array($class, [Customer::class, Team::class]) ? new $class('') : new $class();
    (new ReflectionProperty($class, 'id'))->setValue($entity, $id);
    return $entity;
}
$user = fn (int $id) => entity(User::class, $id);
$team = function (int $id, array $leads, array $members) {
    $team = entity(Team::class, $id);
    foreach ($leads as $lead) { $team->addTeamlead($lead); }
    foreach ($members as $member) { $team->addUser($member); }
    return $team;
};
$none = [Project::class => false, Customer::class => false, Activity::class => false];
$all = [Project::class => true, Customer::class => true, Activity::class => true];
$only = fn (string $class) => [$class => true] + $none;
$own = function (?callable $change = null) use ($user) {
    $worker = $user(2);
    $query = new TimesheetQuery();
    $query->setUser($worker);
    $query->setCurrentUser($worker);
    if ($change !== null) { $change($query); }
    return $query;
};
$search = fn (string $term) => $own(fn ($q) => $q->setSearchTerm(new SearchTerm($term)));
$queries = ['default' => [$none, $own()]];
foreach (['begin', 'end', 'duration', 'rate', 'hourlyRate', 'customer', 'project', 'activity', 'description', 'billable', 'exported'] as $column) {
    $queries["order_$column"] = [$none, $own(fn ($q) => $q->setOrderBy($column)->setOrder('ASC'))];
}
$queries += [
    'state_running' => [$none, $own(fn ($q) => $q->setState(TimesheetQuery::STATE_RUNNING))],
    'state_stopped' => [$none, $own(fn ($q) => $q->setState(TimesheetQuery::STATE_STOPPED))],
    'exported' => [$none, $own(fn ($q) => $q->setExported(TimesheetQuery::STATE_EXPORTED))],
    'not_exported' => [$none, $own(fn ($q) => $q->setExported(TimesheetQuery::STATE_NOT_EXPORTED))],
    'billable' => [$none, $own(fn ($q) => $q->setBillable(true))],
    'not_billable' => [$none, $own(fn ($q) => $q->setBillable(false))],
    'dates' => [$none, $own(function ($q) { $q->setBegin(new DateTime('2026-03-01 12:00', new DateTimeZone('Asia/Tokyo'))); $q->setEnd(new DateTime('2026-03-31 12:00', new DateTimeZone('Asia/Tokyo'))); })],
    'selected' => [$none, $own(function ($q) { $q->addActivity(entity(Activity::class, 3)); $q->addProject(entity(Project::class, 4)); $q->addProject(entity(Project::class, 5)); $q->addCustomer(entity(Customer::class, 6)); $q->addTag(entity(Tag::class, 7)); })],
    'modified_after' => [$none, $own(fn ($q) => $q->setModifiedAfter(new DateTimeImmutable('2026-03-01 12:00', new DateTimeZone('UTC'))))],
    'teams_all_no_team' => [$all, $own()],
    'teams_project_no_team' => [$only(Project::class), $own()],
    'teams_customer_no_team' => [$only(Customer::class), $own()],
    'teams_activity_no_team' => [$only(Activity::class), $own()],
];
$member = $user(2); $other = $user(3); $team(10, [$other], [$member]); $second = $team(11, [], [$member]);
$memberQuery = function () use ($member) { $q = new TimesheetQuery(); $q->setUser($member); $q->setCurrentUser($member); return $q; };
foreach (['all' => $all, 'none' => $none, 'project' => $only(Project::class), 'customer' => $only(Customer::class), 'activity' => $only(Activity::class)] as $name => $restrictions) {
    $queries["teams_{$name}_member"] = [$restrictions, $memberQuery()];
}
$leadQuery = new TimesheetQuery(); $leadQuery->setCurrentUser($other);
$queries['everyone_teamlead'] = [$all, $leadQuery];
$plainQuery = new TimesheetQuery(); $plainQuery->setCurrentUser($member);
$queries['everyone_member'] = [$all, $plainQuery];
$usersQuery = new TimesheetQuery(); $usersQuery->setCurrentUser($other); $usersQuery->addUser($user(4)); $usersQuery->addUser($user(5));
$queries['two_users_teamlead'] = [$all, $usersQuery];
$boss = $user(1); $boss->addRole('ROLE_SUPER_ADMIN');
$bossQuery = new TimesheetQuery(); $bossQuery->setCurrentUser($boss);
$queries['everyone_super_admin'] = [$all, $bossQuery];
foreach (['one' => 'foo', 'two' => ' foo  bar ', 'excluded' => 'foo !bar', 'only_excluded' => '!bar', 'mark' => '!', 'wildcards' => '50%_!', 'field' => 'a:b', 'field_any' => 'a:*', 'field_missing' => 'a:~', 'field_empty' => 'a:""', 'field_excluded' => 'a:!b foo', 'field_internal' => '__a:b', 'field_letters' => 'é:b', 'colon' => 'a:', 'two_colons' => 'a:b:c', 'empty' => ' '] as $name => $term) {
    $queries["search_$name"] = [$none, $search($term)];
}
$repository = $em->getRepository(Timesheet::class);
$describe = function (Doctrine\ORM\QueryBuilder $builder): array {
    $parameters = [];
    foreach ($builder->getParameters() as $parameter) {
        $value = $parameter->getValue();
        $plain = fn ($v) => match (true) { $v instanceof DateTimeInterface => $v->format(DATE_ATOM), is_object($v) => $v->getId(), default => $v };
        $parameters[$parameter->getName()] = is_array($value) ? array_map($plain, $value) : $plain($value);
    }
    return ['dql' => $builder->getDQL(), 'parameters' => (object) $parameters];
};
foreach ($queries as $name => [$restrictions, $query]) {
    (new ReflectionProperty(TimesheetRepository::class, 'hasTeamRestrictions'))->setValue($repository, $restrictions);
    $out['queries'][$name] = $describe($repository->getQueryBuilderForQuery($query));
}
// The choices of the search form.
foreach (['no_team' => $user(2), 'member' => $member, 'super_admin' => $boss] as $who => $viewer) {
    foreach (['none' => [], 'some' => [4, 5]] as $selection => $ids) {
        $customers = new App\Repository\Query\CustomerFormTypeQuery();
        $customers->setUser($viewer);
        $customers->setAllowCustomerPreselect(true);
        $customers->setCustomers($ids);
        $projects = new App\Repository\Query\ProjectFormTypeQuery();
        $projects->setUser($viewer);
        $projects->setIgnoreDate(true);
        $projects->setCustomers($ids);
        $projects->setProjects($ids);
        $out['choices']["customers_{$who}_$selection"] = $describe($em->getRepository(Customer::class)->getQueryBuilderForFormType($customers));
        $out['choices']["projects_{$who}_$selection"] = $describe($em->getRepository(Project::class)->getQueryBuilderForFormType($projects));
        foreach (['none' => [], 'some' => [7, 8]] as $of => $projectIds) {
            $activities = new App\Repository\Query\ActivityFormTypeQuery();
            $activities->setUser($viewer);
            $activities->setActivities($ids);
            $activities->setProjects($projectIds);
            $out['choices']["activities_{$who}_{$selection}_of_$of"] = $describe($em->getRepository(Activity::class)->getQueryBuilderForFormType($activities));
        }
    }
}
// The choices of the forms of a customer.
foreach (['no_team' => $user(2), 'member' => $member, 'super_admin' => $boss] as $who => $viewer) {
    $ignored = new Customer('ignored');
    (new ReflectionProperty(Customer::class, 'id'))->setValue($ignored, 4);
    $customers = new App\Repository\Query\CustomerFormTypeQuery();
    $customers->setUser($viewer);
    $customers->setCustomerToIgnore($ignored);
    $out['choices']["other_customers_$who"] = $describe($em->getRepository(Customer::class)->getQueryBuilderForFormType($customers));
    $projects = new App\Repository\Query\ProjectFormTypeQuery();
    $projects->setUser($viewer);
    $projects->setIgnoreDate(true);
    $projects->setProjectToIgnore(entity(Project::class, 4));
    $out['choices']["other_projects_$who"] = $describe($em->getRepository(Project::class)->getQueryBuilderForFormType($projects));
    $activities = new App\Repository\Query\ActivityFormTypeQuery();
    $activities->setUser($viewer);
    $activities->addProject(entity(Project::class, 7));
    $activities->setActivityToIgnore(entity(Activity::class, 4));
    $out['choices']["other_activities_$who"] = $describe($em->getRepository(Activity::class)->getQueryBuilderForFormType($activities));
    $teams = new App\Repository\Query\TeamQuery();
    $teams->setCurrentUser($viewer);
    $out['choices']["teams_$who"] = $describe($em->getRepository(App\Entity\Team::class)->getQueryBuilderForFormType($teams));
}
$out['choices']['invoice_templates'] = $describe($em->getRepository(App\Entity\InvoiceTemplate::class)->getQueryBuilderForFormType());
$out['choices']['tags'] = $describe($em->getRepository(Tag::class)->getQueryBuilderForFormType(new App\Repository\Query\TagFormTypeQuery()));
// The list of the customers.
$customers = [
    'default' => fn (CustomerQuery $q) => null,
    'country' => fn (CustomerQuery $q) => $q->setCountry('DE'),
    'hidden' => fn (CustomerQuery $q) => $q->setVisibility(CustomerQuery::SHOW_HIDDEN),
    'both' => fn (CustomerQuery $q) => $q->setVisibility(CustomerQuery::SHOW_BOTH),
    'member' => fn (CustomerQuery $q) => $q->setCurrentUser($member),
    'super_admin' => fn (CustomerQuery $q) => $q->setCurrentUser($boss),
    'search' => fn (CustomerQuery $q) => $q->setSearchTerm(new SearchTerm('foo !bar a:b baz')),
    'search_excluded' => fn (CustomerQuery $q) => $q->setSearchTerm(new SearchTerm('!bar')),
];
foreach (CustomerQuery::CUSTOMER_ORDER_ALLOWED as $column) {
    $customers["order_$column"] = fn (CustomerQuery $q) => $q->setOrderBy($column)->setOrder('DESC');
}
$method = new ReflectionMethod(App\Repository\CustomerRepository::class, 'getQueryBuilderForQuery');
foreach ($customers as $name => $change) {
    $query = new CustomerQuery();
    $query->setCurrentUser($user(2));
    $change($query);
    $out['customers'][$name] = $describe($method->invoke($em->getRepository(Customer::class), $query)) + ['filters' => $query->countFilter()];
}
// The list of the projects.
$projects = [
    'default' => fn (ProjectQuery $q) => null,
    'customers' => function (ProjectQuery $q) { $q->addCustomer(entity(Customer::class, 4)); $q->addCustomer(entity(Customer::class, 5)); },
    'hidden' => fn (ProjectQuery $q) => $q->setVisibility(ProjectQuery::SHOW_HIDDEN),
    'both' => fn (ProjectQuery $q) => $q->setVisibility(ProjectQuery::SHOW_BOTH),
    'member' => fn (ProjectQuery $q) => $q->setCurrentUser($member),
    'super_admin' => fn (ProjectQuery $q) => $q->setCurrentUser($boss),
    'search' => fn (ProjectQuery $q) => $q->setSearchTerm(new SearchTerm('foo !bar a:b baz')),
    'start' => fn (ProjectQuery $q) => $q->setProjectStart(new DateTime('2026-03-01 12:00', new DateTimeZone('Asia/Tokyo'))),
    'end' => fn (ProjectQuery $q) => $q->setProjectEnd(new DateTime('2026-03-31 12:00', new DateTimeZone('Asia/Tokyo'))),
    'period' => fn (ProjectQuery $q) => $q->setProjectStart(new DateTime('2026-03-01 12:00', new DateTimeZone('Asia/Tokyo')))->setProjectEnd(new DateTime('2026-03-31 12:00', new DateTimeZone('Asia/Tokyo'))),
    'global_activities' => fn (ProjectQuery $q) => $q->setGlobalActivities(true),
    'no_global_activities' => fn (ProjectQuery $q) => $q->setGlobalActivities(false),
    'search_excluded' => fn (ProjectQuery $q) => $q->setSearchTerm(new SearchTerm('!bar')),
];
foreach (ProjectQuery::PROJECT_ORDER_ALLOWED as $column) {
    $projects["order_$column"] = fn (ProjectQuery $q) => $q->setOrderBy($column)->setOrder('DESC');
}
$method = new ReflectionMethod(App\Repository\ProjectRepository::class, 'getQueryBuilderForQuery');
foreach ($projects as $name => $change) {
    $query = new ProjectQuery();
    $query->setCurrentUser($user(2));
    $change($query);
    $out['project_list'][$name] = $describe($method->invoke($em->getRepository(Project::class), $query)) + ['filters' => $query->countFilter()];
}
// The projects on the page of a customer.
$method = new ReflectionMethod(App\Repository\ProjectRepository::class, 'getQueryBuilderForQuery');
foreach (['no_team' => $user(2), 'member' => $member, 'super_admin' => $boss] as $who => $viewer) {
    $query = new App\Repository\Query\ProjectQuery();
    $query->setCurrentUser($viewer);
    $query->addCustomer(entity(Customer::class, 4));
    $query->setVisibility(App\Repository\Query\VisibilityInterface::SHOW_BOTH);
    $query->addOrderGroup('visible', 'DESC');
    $query->addOrderGroup('name', 'ASC');
    $out['projects'][$who] = $describe($method->invoke($em->getRepository(Project::class), $query));
}
// The activities on the page of a project.
$method = new ReflectionMethod(App\Repository\ActivityRepository::class, 'getQueryBuilderForQuery');
foreach (['no_team' => $user(2), 'member' => $member, 'super_admin' => $boss] as $who => $viewer) {
    $query = new ActivityQuery();
    $query->setCurrentUser($viewer);
    $query->addProject(entity(Project::class, 4));
    $query->setExcludeGlobals(true);
    $query->setVisibility(ActivityQuery::SHOW_BOTH);
    $query->addOrderGroup('visible', 'DESC');
    $query->addOrderGroup('name', 'ASC');
    $out['activities'][$who] = $describe($method->invoke($em->getRepository(Activity::class), $query));
}
// The list of the activities.
$activities = [
    'default' => fn (ActivityQuery $q) => null,
    'customers' => function (ActivityQuery $q) { $q->addCustomer(entity(Customer::class, 4)); $q->addCustomer(entity(Customer::class, 5)); },
    'projects' => function (ActivityQuery $q) { $q->addCustomer(entity(Customer::class, 4)); $q->addProject(entity(Project::class, 7)); $q->addProject(entity(Project::class, 8)); },
    'globals' => fn (ActivityQuery $q) => $q->setGlobalsOnly(true),
    'hidden' => fn (ActivityQuery $q) => $q->setVisibility(ActivityQuery::SHOW_HIDDEN),
    'both' => fn (ActivityQuery $q) => $q->setVisibility(ActivityQuery::SHOW_BOTH),
    'member' => fn (ActivityQuery $q) => $q->setCurrentUser($member),
    'super_admin' => fn (ActivityQuery $q) => $q->setCurrentUser($boss),
    'search' => fn (ActivityQuery $q) => $q->setSearchTerm(new SearchTerm('foo !bar a:b baz')),
    'search_excluded' => fn (ActivityQuery $q) => $q->setSearchTerm(new SearchTerm('!bar')),
];
foreach (ActivityQuery::ACTIVITY_ORDER_ALLOWED as $column) {
    $activities["order_$column"] = fn (ActivityQuery $q) => $q->setOrderBy($column)->setOrder('DESC');
}
foreach ($activities as $name => $change) {
    $query = new ActivityQuery();
    $query->setCurrentUser($user(2));
    $change($query);
    $out['activity_list'][$name] = $describe($method->invoke($em->getRepository(Activity::class), $query)) + ['filters' => $query->countFilter()];
}
// The list of the tags.
$tags = [
    'default' => fn (TagQuery $q) => null,
    'hidden' => fn (TagQuery $q) => $q->setVisibility(TagQuery::SHOW_HIDDEN),
    'both' => fn (TagQuery $q) => $q->setVisibility(TagQuery::SHOW_BOTH),
    'search' => fn (TagQuery $q) => $q->setSearchTerm(new SearchTerm('foo !bar a:b baz')),
    'search_excluded' => fn (TagQuery $q) => $q->setSearchTerm(new SearchTerm('!bar')),
];
foreach (TagQuery::TAG_ORDER_ALLOWED as $column) {
    $tags["order_$column"] = fn (TagQuery $q) => $q->setOrderBy($column)->setOrder('DESC');
}
$method = new ReflectionMethod(App\Repository\TagRepository::class, 'getQueryBuilderForQuery');
foreach ($tags as $name => $change) {
    $query = new TagQuery();
    $change($query);
    $out['tag_list'][$name] = $describe($method->invoke($em->getRepository(Tag::class), $query)) + ['filters' => $query->countFilter()];
}
// The list of the teams.
$teams = [
    'default' => fn (TeamQuery $q) => null,
    'users' => function (TeamQuery $q) use ($user) { $q->addUser($user(4)); $q->addUser($user(5)); },
    'super_admin' => fn (TeamQuery $q) => $q->setCurrentUser($boss),
    'super_admin_users' => function (TeamQuery $q) use ($user, $boss) { $q->setCurrentUser($boss); $q->addUser($user(4)); },
    'search' => fn (TeamQuery $q) => $q->setSearchTerm(new SearchTerm('foo !bar a:b b%_z')),
    'search_excluded' => fn (TeamQuery $q) => $q->setSearchTerm(new SearchTerm('!bar')),
    'order' => fn (TeamQuery $q) => $q->setOrder('DESC'),
];
$method = new ReflectionMethod(App\Repository\TeamRepository::class, 'getQueryBuilderForQuery');
foreach ($teams as $name => $change) {
    $query = new TeamQuery();
    $query->setCurrentUser($user(2));
    $change($query);
    $out['team_list'][$name] = $describe($method->invoke($em->getRepository(Team::class), $query)) + ['filters' => $query->countFilter()];
}
// The members of a team after each change.
$changed = new Team('changed');
$users = [2 => $user(2), 3 => $user(3)];
$memberships = fn () => array_map(fn ($user) => count($user->getMemberships()), array_values($users));
foreach ([['addTeamlead', 2], ['addUser', 3], ['addTeamlead', 2], ['addTeamlead', 3], ['addUser', 2], ['removeUser', 2], ['removeUser', 2], ['addUser', 2], ['removeUser', 3]] as [$name, $id]) {
    $changed->$name($users[$id]);
    $list = array_map(fn ($member) => [$member->getUser()->getId(), $member->isTeamlead()], $changed->getMembers()->getValues());
    $out['members'][] = [$name, $id, $list, $changed->hasTeamleads(), $memberships()];
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
