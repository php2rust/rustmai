<?php

namespace KimaiPlugin\ExampleBundle\WorkingTime;

use App\WorkingTime\Calculator\WorkingTimeCalculator;

final class WeekCalculator implements WorkingTimeCalculator
{
    public function getWorkHoursForDay(\DateTimeInterface $dateTime): int
    {
        return $this->isWorkDay($dateTime) ? 8 * 3600 : 0;
    }

    public function isWorkDay(\DateTimeInterface $dateTime): bool
    {
        return (int) $dateTime->format('N') < 6;
    }
}
