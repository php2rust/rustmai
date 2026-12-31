<?php

namespace KimaiPlugin\ExampleBundle\Calendar;

use App\Calendar\DragAndDropEntry;

final class BreakEntry implements DragAndDropEntry
{
    public function __construct(private readonly int $minutes)
    {
    }

    public function getData(): array
    {
        return ['minutes' => $this->minutes, 'description' => 'Break & "rest"'];
    }

    public function getTitle(): string
    {
        return $this->minutes . ' min.';
    }

    public function getColor(): string
    {
        return '#cccccc';
    }

    public function getBlockName(): ?string
    {
        return null;
    }
}
