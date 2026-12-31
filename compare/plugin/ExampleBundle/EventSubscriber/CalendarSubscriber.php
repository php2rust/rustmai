<?php

namespace KimaiPlugin\ExampleBundle\EventSubscriber;

use App\Calendar\CalendarSource;
use App\Calendar\CalendarSourceType;
use App\Calendar\GoogleSource;
use App\Event\CalendarConfigurationEvent;
use App\Event\CalendarDragAndDropSourceEvent;
use App\Event\CalendarGoogleSourceEvent;
use App\Event\CalendarSourceEvent;
use App\Event\RecentActivityEvent;
use KimaiPlugin\ExampleBundle\Calendar\BreakSource;
use Symfony\Component\EventDispatcher\EventSubscriberInterface;

/**
 * Adds calendars and a box with entries to the page of the calendar.
 */
final class CalendarSubscriber implements EventSubscriberInterface
{
    public static function getSubscribedEvents(): array
    {
        return [
            CalendarConfigurationEvent::class => 'configure',
            CalendarGoogleSourceEvent::class => 'google',
            CalendarSourceEvent::class => 'sources',
            CalendarDragAndDropSourceEvent::class => 'drag',
            RecentActivityEvent::class => 'recent',
        ];
    }

    public function configure(CalendarConfigurationEvent $event): void
    {
        $event->setConfiguration(['dayLimit' => 7, 'unknown' => 1]);
    }

    public function google(CalendarGoogleSourceEvent $event): void
    {
        $name = $event->getUser()->getUserIdentifier();
        $event->addSource(new GoogleSource('example of ' . $name, $name . '@group.calendar.example.test', '#ff0000'));
    }

    public function sources(CalendarSourceEvent $event): void
    {
        $holidays = new CalendarSource(CalendarSourceType::ICAL, 'holidays', '/holidays.ics?a=1&b=2', '#ffffff');
        $shifts = new CalendarSource(CalendarSourceType::JSON, 'shifts', '/shifts/' . $event->getUser()->getId(), '#00ff00');
        $shifts->addOption('editable', false);
        $shifts->addOption('name', 'Shifts <1/2>');
        $event->addSource($holidays);
        $event->addSource($shifts);
    }

    public function drag(CalendarDragAndDropSourceEvent $event): void
    {
        if ($event->getUser()->getUserIdentifier() === 'boss') {
            $event->addSource(new BreakSource($event->getMaxEntries()));
        }
    }

    /**
     * Records that nobody pays are not a good pattern for new ones.
     */
    public function recent(RecentActivityEvent $event): void
    {
        foreach ($event->getRecentActivities() as $record) {
            if (!$record->isBillable()) {
                $event->removeRecentActivity($record);
            }
        }
    }
}
