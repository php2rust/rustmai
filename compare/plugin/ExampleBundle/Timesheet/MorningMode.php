<?php

namespace KimaiPlugin\ExampleBundle\Timesheet;

use App\Entity\Timesheet;
use App\Timesheet\TrackingMode\TrackingModeInterface;
use Symfony\Component\HttpFoundation\Request;

/**
 * A new record begins at half past seven. The user gives its duration.
 */
final class MorningMode implements TrackingModeInterface
{
    public function getId(): string
    {
        return 'morning';
    }

    public function create(Timesheet $timesheet, ?Request $request = null): void
    {
        if ($timesheet->getBegin() === null) {
            $zone = new \DateTimeZone($timesheet->getUser()->getTimezone());
            $timesheet->setBegin((new \DateTime('now', $zone))->setTime(7, 30, 0, 0));
        }
    }

    public function canEditBegin(): bool
    {
        return true;
    }

    public function canEditEnd(): bool
    {
        return false;
    }

    public function canEditDuration(): bool
    {
        return true;
    }

    public function canUpdateTimesWithAPI(): bool
    {
        return true;
    }

    public function canSeeBeginAndEndTimes(): bool
    {
        return false;
    }

    public function getEditTemplate(): string
    {
        return 'timesheet/edit-default.html.twig';
    }
}
