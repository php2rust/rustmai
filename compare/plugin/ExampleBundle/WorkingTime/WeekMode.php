<?php

namespace KimaiPlugin\ExampleBundle\WorkingTime;

use App\Entity\User;
use App\WorkingTime\Calculator\WorkingTimeCalculator;
use App\WorkingTime\Mode\WorkingTimeMode;
use Symfony\Component\Form\FormBuilderInterface;

/**
 * A contract with eight hours from Monday to Friday.
 */
final class WeekMode implements WorkingTimeMode
{
    public function getId(): string
    {
        return 'example';
    }

    public function getOrder(): int
    {
        return 5;
    }

    public function getName(): string
    {
        return 'example.week';
    }

    public function getFormFields(): array
    {
        return [];
    }

    public function buildForm(FormBuilderInterface $builder, array $options): void
    {
    }

    public function getCalculator(User $user): WorkingTimeCalculator
    {
        return new WeekCalculator();
    }
}
