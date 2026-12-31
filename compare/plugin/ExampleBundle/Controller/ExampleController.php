<?php

namespace KimaiPlugin\ExampleBundle\Controller;

use App\Configuration\SystemConfiguration;
use App\Controller\AbstractController;
use App\Utils\PageSetup;
use KimaiPlugin\ExampleBundle\EventLog;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\Response;
use Symfony\Component\Routing\Attribute\Route;
use Symfony\Component\Security\Http\Attribute\IsGranted;

#[Route(path: '/admin/example')]
final class ExampleController extends AbstractController
{
    #[Route(path: '', name: 'example_index', methods: ['GET'])]
    #[IsGranted('view_example')]
    public function index(EventLog $log, SystemConfiguration $configuration): Response
    {
        $page = new PageSetup('example.title');
        $page->setActionName('example');

        return $this->render('@Example/index.html.twig', [
            'page_setup' => $page,
            'greeting' => $configuration->find('example.greeting'),
            'events' => $log->newest((int) $configuration->find('example.limit')),
        ]);
    }

    #[Route(path: '/clear', name: 'example_clear', methods: ['POST'])]
    #[IsGranted('clear_example')]
    public function clear(EventLog $log, Request $request): Response
    {
        if ($this->isCsrfTokenValid('example.clear', $request->request->getString('_token'))) {
            $log->clear();
            $this->flashSuccess('action.delete.success');
        } else {
            $this->flashError('action.csrf.error');
        }

        return $this->redirectToRoute('example_index');
    }
}
