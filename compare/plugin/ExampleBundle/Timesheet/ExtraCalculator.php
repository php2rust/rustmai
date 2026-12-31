<?php

namespace KimaiPlugin\ExampleBundle\Timesheet;

use App\Entity\Timesheet;
use App\Timesheet\CalculatorInterface;

/**
 * Work with "[extra]" in its description costs 10 more.
 */
final class ExtraCalculator implements CalculatorInterface
{
    public function calculate(Timesheet $record, array $changeset): void
    {
        if (str_contains((string) $record->getDescription(), '[extra]')) {
            $record->setRate(($record->getRate() ?? 0.0) + 10.0);
        }
    }

    public function getPriority(): int
    {
        return 1000;
    }
}
