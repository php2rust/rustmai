<?php

namespace KimaiPlugin\ExampleBundle\Invoice;

use App\Entity\ExportableItem;
use App\Invoice\Calculator\AbstractSumInvoiceCalculator;
use App\Invoice\InvoiceItem;

/**
 * One line for each category, with the category as description.
 */
final class CategoryCalculator extends AbstractSumInvoiceCalculator
{
    public function getIdentifiers(ExportableItem $invoiceItem): array
    {
        return [$invoiceItem->getCategory()];
    }

    protected function mergeSumInvoiceItem(InvoiceItem $invoiceItem, ExportableItem $entry): void
    {
        $invoiceItem->setDescription($entry->getCategory());
    }

    public function getId(): string
    {
        return 'example';
    }
}
