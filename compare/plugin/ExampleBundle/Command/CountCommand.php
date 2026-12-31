<?php

namespace KimaiPlugin\ExampleBundle\Command;

use KimaiPlugin\ExampleBundle\EventLog;
use Symfony\Component\Console\Attribute\AsCommand;
use Symfony\Component\Console\Command\Command;
use Symfony\Component\Console\Input\InputInterface;
use Symfony\Component\Console\Output\OutputInterface;

#[AsCommand(name: 'example:count', description: 'Shows the number of the events')]
final class CountCommand extends Command
{
    public function __construct(private readonly EventLog $log)
    {
        parent::__construct();
    }

    protected function execute(InputInterface $input, OutputInterface $output): int
    {
        $output->writeln((string) $this->log->count());

        return Command::SUCCESS;
    }
}
