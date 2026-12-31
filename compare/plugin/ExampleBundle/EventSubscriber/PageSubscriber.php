<?php

namespace KimaiPlugin\ExampleBundle\EventSubscriber;

use App\Configuration\SystemConfiguration;
use App\Entity\UserPreference;
use App\Event\ConfigureMainMenuEvent;
use App\Event\DashboardEvent;
use App\Event\PageActionsEvent;
use App\Event\PermissionSectionsEvent;
use App\Event\SystemConfigurationEvent;
use App\Event\ThemeEvent;
use App\Event\ThemeJavascriptTranslationsEvent;
use App\Event\UserPreferenceEvent;
use App\Form\Model\Configuration;
use App\Form\Model\SystemConfiguration as Section;
use App\Form\Type\YesNoType;
use App\Model\PermissionSection;
use App\Utils\MenuItemModel;
use Symfony\Component\EventDispatcher\EventSubscriberInterface;
use Symfony\Component\Form\Extension\Core\Type\IntegerType;
use Symfony\Component\Form\Extension\Core\Type\TextType;
use Symfony\Component\Routing\Generator\UrlGeneratorInterface;
use Symfony\Component\Security\Core\Authorization\AuthorizationCheckerInterface;
use Symfony\Component\Validator\Constraints\GreaterThan;
use Symfony\Component\Validator\Constraints\Length;
use Symfony\Contracts\Translation\TranslatorInterface;

/**
 * Changes the pages of Kimai.
 */
final class PageSubscriber implements EventSubscriberInterface
{
    public function __construct(
        private readonly AuthorizationCheckerInterface $auth,
        private readonly UrlGeneratorInterface $urls,
        private readonly SystemConfiguration $configuration,
        private readonly TranslatorInterface $translator,
    ) {
    }

    public static function getSubscribedEvents(): array
    {
        return [
            ConfigureMainMenuEvent::class => 'menu',
            DashboardEvent::class => 'dashboard',
            PermissionSectionsEvent::class => 'permissions',
            SystemConfigurationEvent::class => 'settings',
            UserPreferenceEvent::class => 'preferences',
            ThemeJavascriptTranslationsEvent::class => 'scriptTexts',
            ThemeEvent::STYLESHEET => 'style',
            ThemeEvent::CONTENT_BEFORE => 'note',
            'actions.example' => 'pageActions',
            'actions.customer' => 'customerActions',
            'actions.tags' => ['tagActions', -10],
        ];
    }

    public function menu(ConfigureMainMenuEvent $event): void
    {
        if ($this->auth->isGranted('view_example')) {
            $item = new MenuItemModel('example', 'example.title', 'example_index', [], 'fas fa-flask');
            $item->setChildRoutes(['example_clear']);
            $event->getAppsMenu()->addChild($item);
        }
        $event->getReportingMenu()?->addChild(new MenuItemModel('example_report', 'example', 'example_index', [], 'reporting'));
    }

    public function dashboard(DashboardEvent $event): void
    {
        $event->addWidget('ExampleEvents', 10);
        $event->addWidget('TotalsCustomer');
    }

    public function permissions(PermissionSectionsEvent $event): void
    {
        $event->addSection(new PermissionSection('Example', '_example'));
    }

    public function settings(SystemConfigurationEvent $event): void
    {
        $section = new Section('example');
        $section->setConfiguration([
            (new Configuration('example.greeting'))
                ->setType(TextType::class)
                ->setTranslationDomain('system-configuration'),
            (new Configuration('example.limit'))
                ->setType(IntegerType::class)
                ->setConstraints([new GreaterThan(['value' => 0])])
                ->setTranslationDomain('system-configuration'),
            (new Configuration('example.note'))
                ->setType(YesNoType::class)
                ->setTranslationDomain('system-configuration'),
        ]);
        $event->addConfiguration($section);
    }

    public function preferences(UserPreferenceEvent $event): void
    {
        $event->addPreference(
            (new UserPreference('example_mood', 'happy'))
                ->setOrder(1000)
                ->setSection('example')
                ->setType(TextType::class)
                ->setConstraints([new Length(['max' => 10])])
                ->setOptions(['label' => 'example.mood'])
        );
    }

    public function scriptTexts(ThemeJavascriptTranslationsEvent $event): void
    {
        $event->setTranslation('example.hello', 'example.hello');
    }

    public function style(ThemeEvent $event): void
    {
        $event->addContent('<style>#example-note { border-style: dashed }</style>');
    }

    public function note(ThemeEvent $event): void
    {
        $name = $event->getUser()?->getDisplayName();
        if ($name === null || !$this->configuration->find('example.note')) {
            return;
        }
        $text = $this->translator->trans('example.note', ['%name%' => $name]);
        $event->addContent('<div class="alert" id="example-note">' . htmlspecialchars($text) . '</div>');
    }

    public function pageActions(PageActionsEvent $event): void
    {
        if ($this->auth->isGranted('system_configuration')) {
            $event->addConfig($this->path($event, 'system_configuration_section', ['section' => 'example']));
        }
        $event->addDivider();
        $event->addAction('help', ['url' => 'https://github.com/php2rust/rustmai', 'target' => '_blank']);
    }

    public function customerActions(PageActionsEvent $event): void
    {
        $customer = $event->getPayload()['customer'];
        $event->addAction('example', [
            'title' => 'example.title',
            'url' => $this->path($event, 'example_index', ['customer' => $customer->getId()]),
        ]);
        $event->addActionToSubmenu('filter', 'example', [
            'title' => 'example.events',
            'url' => $this->path($event, 'example_index'),
        ]);
    }

    public function tagActions(PageActionsEvent $event): void
    {
        $event->removeAction('create');
    }

    private function path(PageActionsEvent $event, string $route, array $parameters = []): string
    {
        if ($event->getLocale() !== null) {
            $parameters['_locale'] = $event->getLocale();
        }

        return $this->urls->generate($route, $parameters);
    }
}
