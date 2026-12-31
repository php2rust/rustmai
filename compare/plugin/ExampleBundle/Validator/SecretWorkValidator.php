<?php

namespace KimaiPlugin\ExampleBundle\Validator;

use App\Entity\Timesheet;
use Symfony\Component\Validator\Constraint;
use Symfony\Component\Validator\ConstraintValidator;

final class SecretWorkValidator extends ConstraintValidator
{
    public function validate(mixed $value, Constraint $constraint): void
    {
        if ($value instanceof Timesheet && $constraint instanceof SecretWork && str_contains((string) $value->getDescription(), '[secret]')) {
            $this->context->buildViolation($constraint->message)
                ->atPath('description')
                ->setTranslationDomain('validators')
                ->addViolation();
        }
    }
}
