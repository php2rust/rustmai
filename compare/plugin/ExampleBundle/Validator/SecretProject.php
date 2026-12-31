<?php

namespace KimaiPlugin\ExampleBundle\Validator;

use App\Validator\Constraints\ProjectConstraint;

final class SecretProject extends ProjectConstraint
{
    public function getTargets(): string|array
    {
        return self::CLASS_CONSTRAINT;
    }
}
