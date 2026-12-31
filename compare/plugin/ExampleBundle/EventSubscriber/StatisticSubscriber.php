<?php

namespace KimaiPlugin\ExampleBundle\EventSubscriber;

use App\Event\ActivityBudgetStatisticEvent;
use App\Event\ActivityDetailControllerEvent;
use App\Event\ActivityStatisticEvent;
use App\Event\CustomerDetailControllerEvent;
use App\Event\CustomerStatisticEvent;
use App\Event\ExportItemsQueryEvent;
use App\Event\ProjectBudgetStatisticEvent;
use App\Event\ProjectDetailControllerEvent;
use App\Event\ProjectStatisticEvent;
use App\Event\ReportingEvent;
use App\Event\RevenueStatisticEvent;
use App\Event\TimesheetStatisticsQueryEvent;
use App\Event\UserRevenueStatisticEvent;
use App\Event\WorkContractDetailControllerEvent;
use App\Model\TimesheetCountedStatistic;
use App\Reporting\Report;
use KimaiPlugin\ExampleBundle\Controller\ExampleController;
use Symfony\Component\EventDispatcher\EventSubscriberInterface;

/**
 * Adds a report, boxes in the details pages, and amounts to the statistics.
 */
final class StatisticSubscriber implements EventSubscriberInterface
{
    public static function getSubscribedEvents(): array
    {
        return [
            ReportingEvent::class => 'report',
            CustomerDetailControllerEvent::class => 'box',
            ProjectDetailControllerEvent::class => 'box',
            ActivityDetailControllerEvent::class => 'box',
            WorkContractDetailControllerEvent::class => 'yearBox',
            RevenueStatisticEvent::class => 'revenue',
            UserRevenueStatisticEvent::class => 'userRevenue',
            CustomerStatisticEvent::class => 'customer',
            ProjectStatisticEvent::class => 'project',
            ActivityStatisticEvent::class => 'activity',
            ProjectBudgetStatisticEvent::class => 'projects',
            ActivityBudgetStatisticEvent::class => 'activities',
            TimesheetStatisticsQueryEvent::class => 'query',
            ExportItemsQueryEvent::class => 'export',
        ];
    }

    public function report(ReportingEvent $event): void
    {
        $event->addReport(new Report('example', 'example_index', 'example.title', 'activity', 'messages'));
    }

    public function box(CustomerDetailControllerEvent|ProjectDetailControllerEvent|ActivityDetailControllerEvent $event): void
    {
        $event->addController(ExampleController::class . '::box');
    }

    public function yearBox(WorkContractDetailControllerEvent $event): void
    {
        $event->addController(ExampleController::class . '::yearBox');
    }

    public function revenue(RevenueStatisticEvent $event): void
    {
        $event->addRevenue('EUR', $event->getBegin() === null ? 100 : 12.5);
        $event->addRevenue('CHF', 1);
    }

    public function userRevenue(UserRevenueStatisticEvent $event): void
    {
        $event->addRevenue('EUR', $event->getUser()->getId() * 10);
    }

    public function customer(CustomerStatisticEvent $event): void
    {
        $this->add($event->getStatistic(), $event->getCustomer()->getId());
    }

    public function project(ProjectStatisticEvent $event): void
    {
        $this->add($event->getStatistic(), $event->getProject()->getId());
    }

    public function activity(ActivityStatisticEvent $event): void
    {
        $this->add($event->getStatistic(), $event->getActivity()->getId());
    }

    public function projects(ProjectBudgetStatisticEvent $event): void
    {
        foreach ($event->getModels() as $model) {
            $this->add($model->getStatistic(), $model->getProject()->getId());
            $this->add($model->getStatisticTotal(), $model->getProject()->getId());
        }
    }

    public function activities(ActivityBudgetStatisticEvent $event): void
    {
        foreach ($event->getModels() as $model) {
            $this->add($model->getStatistic(), $model->getActivity()->getId());
            $this->add($model->getStatisticTotal(), $model->getActivity()->getId());
        }
    }

    /**
     * Records of more than 8 hours are not in the reports.
     */
    public function query(TimesheetStatisticsQueryEvent $event): void
    {
        $event->getQueryBuilder()->andWhere('t.duration <= :example')->setParameter('example', 28800);
    }

    public function export(ExportItemsQueryEvent $event): void
    {
        $event->getExportQuery()->setMaxResults(100);
    }

    private function add(?TimesheetCountedStatistic $statistic, int $id): void
    {
        $statistic?->addRate($id);
        $statistic?->addRateBillable($id);
        $statistic?->addDuration($id * 60);
        $statistic?->addDurationBillable($id * 60);
        $statistic?->addInternalRate($id / 2);
        $statistic?->addCounter(1);
    }
}
