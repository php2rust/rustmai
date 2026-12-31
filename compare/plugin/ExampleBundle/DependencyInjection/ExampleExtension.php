<?php

namespace KimaiPlugin\ExampleBundle\DependencyInjection;

use App\Plugin\AbstractPluginExtension;
use Symfony\Component\Config\FileLocator;
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\DependencyInjection\Extension\PrependExtensionInterface;
use Symfony\Component\DependencyInjection\Loader\YamlFileLoader;

final class ExampleExtension extends AbstractPluginExtension implements PrependExtensionInterface
{
    public function load(array $configs, ContainerBuilder $container): void
    {
        $this->registerBundleConfiguration($container, [
            'greeting' => 'Good morning',
            'limit' => 200,
            'note' => true,
        ]);

        $loader = new YamlFileLoader($container, new FileLocator(__DIR__ . '/../Resources/config'));
        $loader->load('services.yaml');
    }

    public function prepend(ContainerBuilder $container): void
    {
        $container->prependExtensionConfig('twig', [
            'paths' => [\dirname(__DIR__) . '/Resources/invoices/' => 'invoice'],
        ]);
        $container->prependExtensionConfig('kimai', [
            'invoice' => [
                'documents' => [\dirname(__DIR__) . '/Resources/invoices/'],
            ],
            'calendar' => [
                'google' => [
                    'sources' => [
                        'holidays' => ['id' => 'de.german#holiday@group.v.calendar.google.com', 'color' => '#ccc'],
                        'team <1>' => ['id' => 'team@group.calendar.example.test'],
                    ],
                ],
            ],
            'permissions' => [
                'roles' => [
                    'ROLE_SUPER_ADMIN' => ['view_example', 'clear_example'],
                    'ROLE_TEAMLEAD' => ['view_example'],
                ],
            ],
        ]);
    }
}
