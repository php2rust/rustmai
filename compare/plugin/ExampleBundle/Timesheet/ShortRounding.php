<?php

namespace KimaiPlugin\ExampleBundle\Timesheet;

use App\Entity\Timesheet;
use App\Timesheet\Rounding\RoundingInterface;

/**
 * Makes each record shorter.
 */
final class ShortRounding implements RoundingInterface
{
    public function getId(): string
    {
        return 'short';
    }

    public function roundBegin(Timesheet $record, int $minutes): void
    {
        $begin = $record->getBegin();
        if ($begin !== null && $minutes > 0) {
            $step = $minutes * 60;
            $record->setBegin((clone $begin)->setTimestamp((int) (ceil($begin->getTimestamp() / $step) * $step)));
        }
    }

    public function roundEnd(Timesheet $record, int $minutes): void
    {
        $end = $record->getEnd();
        if ($end !== null && $minutes > 0) {
            $step = $minutes * 60;
            $record->setEnd((clone $end)->setTimestamp((int) (floor($end->getTimestamp() / $step) * $step)));
        }
    }

    public function roundDuration(Timesheet $record, int $minutes): void
    {
        if ($minutes > 0) {
            $step = $minutes * 60;
            $record->setDuration((int) (floor(($record->getDuration() ?? 0) / $step) * $step));
        }
    }
}
