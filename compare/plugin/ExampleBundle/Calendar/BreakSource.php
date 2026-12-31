<?php

namespace KimaiPlugin\ExampleBundle\Calendar;

use App\Calendar\DragAndDropSource;

/**
 * Breaks that the user can drag into the calendar.
 */
final class BreakSource implements DragAndDropSource
{
    public function __construct(private readonly int $maximum)
    {
    }

    public function getTitle(): string
    {
        return 'example.title';
    }

    public function getTranslationDomain(): string
    {
        return 'messages';
    }

    public function getRoute(): string
    {
        return 'patch_timesheet';
    }

    public function getRouteParams(): array
    {
        return ['id' => '1'];
    }

    public function getRouteReplacer(): array
    {
        return ['1' => 'minutes'];
    }

    public function getMethod(): string
    {
        return 'PATCH';
    }

    public function getEntries(): array
    {
        return array_map(static fn (int $minutes) => new BreakEntry($minutes), \array_slice([15, 30, 60], 0, $this->maximum));
    }

    public function getBlockInclude(): ?string
    {
        return null;
    }
}
