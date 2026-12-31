<?php

namespace KimaiPlugin\ExampleBundle\Invoice;

use App\Invoice\InvoiceItem;
use App\Invoice\InvoiceItemHydrator;
use App\Invoice\InvoiceModel;
use App\Invoice\InvoiceModelHydrator;

/**
 * More values for the templates.
 */
final class InvoiceValues implements InvoiceModelHydrator, InvoiceItemHydrator
{
    private ?InvoiceModel $model = null;

    public function setInvoiceModel(InvoiceModel $model): void
    {
        $this->model = $model;
    }

    public function hydrate(InvoiceModel|InvoiceItem $item): array
    {
        if ($item instanceof InvoiceModel) {
            return [
                'example.records' => \count($item->getEntries()),
                'template.title' => $item->getTemplate()->getTitle() . ' (example)',
            ];
        }

        return ['entry.example' => $this->model->getCustomer()->getName() . ': ' . $item->getAmount()];
    }
}
