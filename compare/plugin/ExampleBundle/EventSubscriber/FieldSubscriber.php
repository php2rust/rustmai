<?php

namespace KimaiPlugin\ExampleBundle\EventSubscriber;

use App\Entity\ActivityMeta;
use App\Entity\CustomerMeta;
use App\Entity\InvoiceMeta;
use App\Entity\InvoiceTemplateMeta;
use App\Entity\MetaTableTypeInterface;
use App\Entity\ProjectMeta;
use App\Entity\TimesheetMeta;
use App\Entity\UserPreference;
use App\Event\AbstractMetaDisplayEvent;
use App\Event\ActivityMetaDefinitionEvent;
use App\Event\ActivityMetaDisplayEvent;
use App\Event\CustomerMetaDefinitionEvent;
use App\Event\CustomerMetaDisplayEvent;
use App\Event\InvoiceMetaDefinitionEvent;
use App\Event\InvoiceMetaDisplayEvent;
use App\Event\InvoiceTemplateMetaDefinitionEvent;
use App\Event\ProjectMetaDefinitionEvent;
use App\Event\ProjectMetaDisplayEvent;
use App\Event\QuickEntryMetaDisplayEvent;
use App\Event\TimesheetMetaDefinitionEvent;
use App\Event\TimesheetMetaDisplayEvent;
use App\Event\UserPreferenceDisplayEvent;
use App\Form\Type\DatePickerType;
use App\Form\Type\DurationType;
use App\Form\Type\YesNoType;
use Symfony\Component\EventDispatcher\EventSubscriberInterface;
use Symfony\Component\Form\Extension\Core\Type\ChoiceType;
use Symfony\Component\Form\Extension\Core\Type\CountryType;
use Symfony\Component\Form\Extension\Core\Type\IntegerType;
use Symfony\Component\Form\Extension\Core\Type\MoneyType;
use Symfony\Component\Form\Extension\Core\Type\NumberType;
use Symfony\Component\Form\Extension\Core\Type\TextareaType;
use Symfony\Component\Form\Extension\Core\Type\TextType;
use Symfony\Component\Validator\Constraints\GreaterThan;
use Symfony\Component\Validator\Constraints\Length;

/**
 * Adds own fields to the records.
 */
final class FieldSubscriber implements EventSubscriberInterface
{
    public static function getSubscribedEvents(): array
    {
        return [
            ActivityMetaDefinitionEvent::class => 'activity',
            CustomerMetaDefinitionEvent::class => 'customer',
            InvoiceMetaDefinitionEvent::class => 'invoice',
            InvoiceTemplateMetaDefinitionEvent::class => 'invoiceTemplate',
            ProjectMetaDefinitionEvent::class => 'project',
            TimesheetMetaDefinitionEvent::class => 'timesheet',
            ActivityMetaDisplayEvent::class => 'show',
            CustomerMetaDisplayEvent::class => 'show',
            InvoiceMetaDisplayEvent::class => 'show',
            ProjectMetaDisplayEvent::class => 'show',
            QuickEntryMetaDisplayEvent::class => 'show',
            TimesheetMetaDisplayEvent::class => 'show',
            UserPreferenceDisplayEvent::class => 'showPreferences',
        ];
    }

    private function field(MetaTableTypeInterface $field, string $name, string $type, int $order): MetaTableTypeInterface
    {
        return $field->setName('example_' . $name)->setLabel('example.' . $name)->setType($type)->setOrder($order)->setIsVisible(true);
    }

    /**
     * @return MetaTableTypeInterface[]
     */
    private function activityFields(): array
    {
        return [
            $this->field(new ActivityMeta(), 'level', NumberType::class, 0)->setConstraints([new GreaterThan(['value' => 0])]),
        ];
    }

    /**
     * @return MetaTableTypeInterface[]
     */
    private function customerFields(): array
    {
        $secret = $this->field(new CustomerMeta(), 'secret', TextType::class, 5)->setIsVisible(false);

        return [
            $this->field(new CustomerMeta(), 'kind', ChoiceType::class, 20)
                ->setOptions(['choices' => ['example.small' => 'small', 'example.large' => 'large'], 'placeholder' => '', 'attr' => ['data-size' => 'yes']]),
            $this->field(new CustomerMeta(), 'since', DatePickerType::class, 10)->setOptions(['input' => 'string']),
            $this->field(new CustomerMeta(), 'origin', CountryType::class, 30)->setOptions(['placeholder' => '']),
            $secret,
        ];
    }

    /**
     * @return MetaTableTypeInterface[]
     */
    private function invoiceFields(): array
    {
        return [$this->field(new InvoiceMeta(), 'paper', YesNoType::class, 0)];
    }

    /**
     * @return MetaTableTypeInterface[]
     */
    private function projectFields(): array
    {
        $code = $this->field(new ProjectMeta(), 'code', TextType::class, 10)
            ->setIsRequired(true)
            ->setConstraints([new Length(['max' => 5])]);
        $code->setValue('P-1');

        return [$code, $this->field(new ProjectMeta(), 'costs', MoneyType::class, 20)];
    }

    /**
     * @return MetaTableTypeInterface[]
     */
    private function timesheetFields(): array
    {
        return [
            $this->field(new TimesheetMeta(), 'place', TextType::class, 20)->setConstraints([new Length(['max' => 20])]),
            $this->field(new TimesheetMeta(), 'urgent', YesNoType::class, 10),
            $this->field(new TimesheetMeta(), 'visitors', IntegerType::class, 30),
            $this->field(new TimesheetMeta(), 'way', DurationType::class, 40),
        ];
    }

    public function activity(ActivityMetaDefinitionEvent $event): void
    {
        foreach ($this->activityFields() as $field) {
            $event->getEntity()->setMetaField($field);
        }
    }

    public function customer(CustomerMetaDefinitionEvent $event): void
    {
        foreach ($this->customerFields() as $field) {
            $event->getEntity()->setMetaField($field);
        }
    }

    public function invoice(InvoiceMetaDefinitionEvent $event): void
    {
        foreach ($this->invoiceFields() as $field) {
            $event->getEntity()->setMetaField($field);
        }
    }

    public function invoiceTemplate(InvoiceTemplateMetaDefinitionEvent $event): void
    {
        $event->getEntity()->setMetaField($this->field(new InvoiceTemplateMeta(), 'greeting', TextareaType::class, 0));
    }

    public function project(ProjectMetaDefinitionEvent $event): void
    {
        foreach ($this->projectFields() as $field) {
            $event->getEntity()->setMetaField($field);
        }
    }

    public function timesheet(TimesheetMetaDefinitionEvent $event): void
    {
        foreach ($this->timesheetFields() as $field) {
            $event->getEntity()->setMetaField($field);
        }
    }

    public function show(AbstractMetaDisplayEvent|QuickEntryMetaDisplayEvent $event): void
    {
        $fields = match ($event::class) {
            ActivityMetaDisplayEvent::class => $this->activityFields(),
            CustomerMetaDisplayEvent::class => $this->customerFields(),
            InvoiceMetaDisplayEvent::class => $this->invoiceFields(),
            ProjectMetaDisplayEvent::class => $this->projectFields(),
            QuickEntryMetaDisplayEvent::class => \array_slice($this->timesheetFields(), 0, 2),
            default => $this->timesheetFields(),
        };
        foreach ($fields as $field) {
            if ($field->isVisible() || $event->getLocation() === CustomerMetaDisplayEvent::EXPORT) {
                $event->addField($field);
            }
        }
    }

    public function showPreferences(UserPreferenceDisplayEvent $event): void
    {
        $event->addPreference((new UserPreference('example_mood'))->setType(TextType::class)->setOptions(['label' => 'example.mood']));
    }
}
