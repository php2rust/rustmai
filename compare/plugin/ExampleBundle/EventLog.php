<?php

namespace KimaiPlugin\ExampleBundle;

use Doctrine\DBAL\Connection;

/**
 * The table with what happened.
 */
final class EventLog
{
    public function __construct(private readonly Connection $connection)
    {
    }

    public function add(string $name, string $records, string $other): void
    {
        $this->connection->executeStatement(
            'INSERT INTO kimai2_ext_example (name, records, other) VALUES (?, ?, ?)',
            [$name, $records, $other]
        );
    }

    /**
     * @return array<int, array<string, mixed>>
     */
    public function newest(int $limit): array
    {
        return $this->connection->fetchAllAssociative(
            'SELECT id, name, records, other FROM kimai2_ext_example ORDER BY id DESC LIMIT ' . max(0, $limit)
        );
    }

    public function count(): int
    {
        return (int) $this->connection->fetchOne('SELECT COUNT(*) FROM kimai2_ext_example');
    }

    public function clear(): void
    {
        $this->connection->executeStatement('DELETE FROM kimai2_ext_example');
    }
}
