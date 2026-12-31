<?php

namespace KimaiPlugin\ExampleBundle\Validator;

use App\Entity\Project;
use Symfony\Component\Validator\Constraint;
use Symfony\Component\Validator\ConstraintValidator;

final class SecretProjectValidator extends ConstraintValidator
{
    public function validate(mixed $value, Constraint $constraint): void
    {
        if ($value instanceof Project && str_contains((string) $value->getName(), 'Secret')) {
            $this->context->buildViolation('This project is a secret.')
                ->atPath('name')
                ->setTranslationDomain('validators')
                ->addViolation();
        }
    }
}
