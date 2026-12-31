<?php

namespace KimaiPlugin\ExampleBundle\Timesheet;

use App\Entity\Timesheet;
use App\Timesheet\CalculatorInterface;

/**
 * A new record of work with "[lunch]" in its description has a break of half
 * an hour. This is before the calculation of the duration.
 */
final class PauseCalculator implements CalculatorInterface
{
    public function calculate(Timesheet $record, array $changeset): void
    {
        if (\count($changeset) === 0 && str_contains((string) $record->getDescription(), '[lunch]')) {
            $record->setBreak(1800);
        }
    }

    public function getPriority(): int
    {
        return 150;
    }
}
