<?php

namespace KimaiPlugin\ExampleBundle\Validator;

use App\Validator\Constraints\TimesheetConstraint;

final class SecretWork extends TimesheetConstraint
{
    public string $message = 'This work is a secret.';

    public function getTargets(): string|array
    {
        return self::CLASS_CONSTRAINT;
    }
}
