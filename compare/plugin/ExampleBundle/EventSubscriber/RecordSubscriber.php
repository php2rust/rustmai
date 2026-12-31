<?php

namespace KimaiPlugin\ExampleBundle\EventSubscriber;

use App\Event;
use KimaiPlugin\ExampleBundle\EventLog;
use Symfony\Component\EventDispatcher\EventSubscriberInterface;

/**
 * Writes the name of each event for a record.
 */
final class RecordSubscriber implements EventSubscriberInterface
{
    public function __construct(private readonly EventLog $log)
    {
    }

    public static function getSubscribedEvents(): array
    {
        $events = [
            Event\InvoiceCreatedEvent::class,
            Event\InvoiceDeleteEvent::class,
            Event\InvoiceStatusChangedEvent::class,
            Event\InvoiceUpdatePostEvent::class,
            Event\InvoiceUpdatePreEvent::class,
            Event\TimesheetCreatePostEvent::class,
            Event\TimesheetCreatePreEvent::class,
            Event\TimesheetDeleteMultiplePreEvent::class,
            Event\TimesheetDeletePreEvent::class,
            Event\TimesheetDuplicatePostEvent::class,
            Event\TimesheetDuplicatePreEvent::class,
            Event\TimesheetRestartPostEvent::class,
            Event\TimesheetRestartPreEvent::class,
            Event\TimesheetStopPostEvent::class,
            Event\TimesheetStopPreEvent::class,
            Event\TimesheetUpdateMultiplePostEvent::class,
            Event\TimesheetUpdateMultiplePreEvent::class,
            Event\TimesheetUpdatePostEvent::class,
            Event\TimesheetUpdatePreEvent::class,
            Event\UserDeletePostEvent::class,
            Event\UserDeletePreEvent::class,
            Event\UserPasswordChangedEvent::class,
        ];
        foreach (['Activity', 'Customer', 'Project', 'Team', 'User'] as $kind) {
            foreach (['Create', 'CreatePre', 'CreatePost', 'UpdatePre', 'UpdatePost'] as $moment) {
                $events[] = 'App\\Event\\' . $kind . $moment . 'Event';
            }
            if ($kind !== 'User') {
                $events[] = 'App\\Event\\' . $kind . 'DeleteEvent';
            }
        }

        return array_fill_keys($events, 'log');
    }

    public function log(object $event): void
    {
        $class = new \ReflectionClass($event);
        $records = [];
        $other = '';
        foreach (['getActivity', 'getCustomer', 'getProject', 'getTeam', 'getInvoice', 'getTimesheet', 'getUser'] as $getter) {
            if (method_exists($event, $getter)) {
                $records[] = $event->$getter();
                break;
            }
        }
        if (method_exists($event, 'getTimesheets')) {
            $records = $event->getTimesheets();
        }
        foreach (['getOriginalTimesheet', 'getReplacementActivity', 'getReplacementCustomer', 'getReplacementProject', 'getReplacementUser'] as $getter) {
            if (method_exists($event, $getter)) {
                $other = (string) $event->$getter()?->getId();
            }
        }
        if (method_exists($event, 'getStatusBefore')) {
            $other = $event->getStatusBefore();
        }
        $ids = array_map(static fn ($record) => (string) $record->getId(), array_values($records));

        $this->log->add($class->getShortName(), implode(',', $ids), $other);
    }
}
