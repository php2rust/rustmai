<?php

namespace KimaiPlugin\ExampleBundle\EventSubscriber;

use App\Event\WorkingTimeYearEvent;
use App\Event\WorkingTimeYearSummaryEvent;
use App\WorkingTime\Model\DayAddon;
use App\WorkingTime\Model\YearSummary;
use Symfony\Component\EventDispatcher\EventSubscriberInterface;

/**
 * The first day of each month is a holiday of one hour.
 */
final class WorkingTimeSubscriber implements EventSubscriberInterface
{
    public static function getSubscribedEvents(): array
    {
        return [
            WorkingTimeYearEvent::class => 'holidays',
            WorkingTimeYearSummaryEvent::class => 'summary',
        ];
    }

    public function holidays(WorkingTimeYearEvent $event): void
    {
        foreach ($event->getYear()->getMonths() as $month) {
            $day = $month->getDays()['_01'] ?? array_values($month->getDays())[0];
            $day->addAddon(new DayAddon('example.holiday', $day->getDay() <= $event->getUntil() ? 3600 : 0, 3600, 'holiday'));
            if ($month->getMonth()->format('n') === '3') {
                $day->addAddon(new DayAddon('Rest <1>', 0, 0));
            }
        }
    }

    public function summary(WorkingTimeYearSummaryEvent $event): void
    {
        $year = $event->getYear();
        if ($year->getUser()->getUserIdentifier() === 'worker') {
            return;
        }
        $times = new YearSummary($year->getYear(), 'example.title');
        $holidays = new YearSummary($year->getYear(), 'example.holiday');
        foreach ($year->getMonths() as $month) {
            $times->getMonth($month->getMonth())->setExpectedTime($month->getExpectedTime($event->getUntil()));
            $times->getMonth($month->getMonth())->setActualTime($month->getActualTime());
            $holidays->getMonth($month->getMonth())->setActualTime(3600);
        }
        $event->addSummary($times);
        $event->addSummary($holidays);
    }
}
