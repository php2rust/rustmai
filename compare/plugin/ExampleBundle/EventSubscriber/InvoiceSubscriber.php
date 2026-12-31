<?php

namespace KimaiPlugin\ExampleBundle\EventSubscriber;

use App\Event\InvoiceDocumentsEvent;
use App\Event\InvoicePostRenderEvent;
use App\Event\InvoicePreRenderEvent;
use KimaiPlugin\ExampleBundle\EventLog;
use Symfony\Component\EventDispatcher\EventSubscriberInterface;

/**
 * Changes the files of invoices.
 */
final class InvoiceSubscriber implements EventSubscriberInterface
{
    public function __construct(private readonly EventLog $log)
    {
    }

    public static function getSubscribedEvents(): array
    {
        return [
            InvoiceDocumentsEvent::class => 'documents',
            InvoicePreRenderEvent::class => 'before',
            InvoicePostRenderEvent::class => 'after',
        ];
    }

    public function documents(InvoiceDocumentsEvent $event): void
    {
        $event->setMaximumAllowedDocuments(50);
    }

    public function before(InvoicePreRenderEvent $event): void
    {
        $records = (string) \count($event->getModel()->getEntries());
        $this->log->add('InvoicePreRenderEvent', $records, $event->getDocument()->getId());
    }

    public function after(InvoicePostRenderEvent $event): void
    {
        if ($event->getDocument()->getId() === 'example') {
            $response = $event->getResponse();
            $response->setContent($response->getContent() . '<!-- ' . $event->getModel()->getInvoiceNumber() . ' -->');
        }
    }
}
