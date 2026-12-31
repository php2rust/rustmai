<?php

namespace KimaiPlugin\ExampleBundle\Invoice;

use App\Invoice\InvoiceModel;
use App\Invoice\NumberGeneratorInterface;

/**
 * The id of the customer and the date.
 */
final class CustomerNumber implements NumberGeneratorInterface
{
    private ?InvoiceModel $model = null;

    public function getId(): string
    {
        return 'example';
    }

    public function setModel(InvoiceModel $model): void
    {
        $this->model = $model;
    }

    public function getInvoiceNumber(): string
    {
        return \sprintf('EX%s/%s', $this->model->getCustomer()->getId(), $this->model->getInvoiceDate()->format('Ymd'));
    }
}
