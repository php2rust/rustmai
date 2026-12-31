<?php

namespace KimaiPlugin\ExampleBundle\EventSubscriber;

use App\Event\EmailEvent;
use App\Event\EmailPasswordResetEvent;
use App\Event\EmailSelfRegistrationEvent;
use App\Event\PermissionsEvent;
use App\Event\UserEmailEvent;
use App\Event\UserInteractiveLoginEvent;
use KimaiPlugin\ExampleBundle\EventLog;
use Symfony\Component\EventDispatcher\EventSubscriberInterface;
use Symfony\Component\Mime\Email;

/**
 * Changes the mails before the program sends them, and the page with the
 * permissions.
 */
final class MailSubscriber implements EventSubscriberInterface
{
    public function __construct(private readonly EventLog $log)
    {
    }

    public static function getSubscribedEvents(): array
    {
        return [
            // The program sends the mail with the priority 100.
            EmailEvent::class => ['other', 200],
            UserEmailEvent::class => ['user', 200],
            EmailSelfRegistrationEvent::class => 'registration',
            EmailPasswordResetEvent::class => 'password',
            UserInteractiveLoginEvent::class => 'login',
            PermissionsEvent::class => 'permissions',
        ];
    }

    public function other(EmailEvent $event): void
    {
        $event->getEmail()->subject('[Example] ' . $event->getEmail()->getSubject());
    }

    public function user(UserEmailEvent $event): void
    {
        $event->getEmail()->replyTo('help-' . $event->getUser()->getUserIdentifier() . '@example.test');
    }

    public function registration(EmailSelfRegistrationEvent $event): void
    {
        $event->getEmail()->bcc('office@example.test');
    }

    public function password(EmailPasswordResetEvent $event): void
    {
        $event->getEmail()->priority(Email::PRIORITY_HIGH);
    }

    public function login(UserInteractiveLoginEvent $event): void
    {
        $this->log->add('UserInteractiveLoginEvent', (string) $event->getUser()->getId(), '');
    }

    public function permissions(PermissionsEvent $event): void
    {
        $event->removeSection('Tags');
        $event->removePermission('Export', 'create_export');
        $event->addPermissions('More', ['view_tag', 'manage_tag']);
    }
}
