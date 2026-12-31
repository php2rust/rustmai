<?php

namespace KimaiPlugin\ExampleBundle\Widget;

use App\Widget\Type\AbstractWidget;
use App\Widget\WidgetInterface;
use KimaiPlugin\ExampleBundle\EventLog;

final class ExampleEvents extends AbstractWidget
{
    public function __construct(private readonly EventLog $log)
    {
    }

    public function getId(): string
    {
        return 'ExampleEvents';
    }

    public function getTitle(): string
    {
        return 'stats.exampleEvents';
    }

    public function getWidth(): int
    {
        return WidgetInterface::WIDTH_SMALL;
    }

    public function getPermissions(): array
    {
        return ['view_example'];
    }

    public function getTemplateName(): string
    {
        return 'widget/widget-counter.html.twig';
    }

    public function getOptions(array $options = []): array
    {
        return array_merge(['icon' => 'activity', 'color' => 'orange'], parent::getOptions($options));
    }

    public function getData(array $options = []): mixed
    {
        return $this->log->count();
    }
}
