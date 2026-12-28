//! The commands of building services.

use super::*;

impl Studio {
    /// Building services: the runs by what they carry, and what is done with them.
    pub(super) fn service_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        {
            use bim_core::Service::*;
            for (id,service) in [
                ("mep.supply",SupplyAir), ("mep.return",ReturnAir), ("mep.exhaust",ExhaustAir),
                ("mep.heat",HeatingSupply), ("mep.heat-return",HeatingReturn), ("mep.gas",Gas),
                ("mep.cold",ColdWater), ("mep.hot",HotWater), ("mep.waste",Waste),
                ("mep.rain",RainWater), ("mep.fire-water",FireWater), ("mep.power",Power), ("mep.data",Data),
            ] {
                let on=app.modeller.tool.is_some_and(|(t,_)|t.service()==Some(service.role()) &&
                    app.modeller.placement.of(t).service==Some(service));
                let icon=if matches!(service,Power|Data) { "draw.l-shape" } else { "draw.line" };
                list.push(Command::new(id,suite_modeller::placement::service_label(service,l),Msg::ServiceRun(service))
                    .icon(small(icon),large(icon)).mode(on).enabled(loaded));
            }
            list.push(Command::new("mep.network",l.text("Netwerk selecteren","Select network"),go(Message::SelectNetwork))
                .icon(small("draw.line"),large("draw.line")).enabled(!app.selected_modelled().is_empty()));
            list.push(Command::new("mep.open",l.text("Open uiteinden","Open ends"),Msg::OpenRuns)
                .icon(small("draw.line"),large("draw.line")).enabled(loaded));
            list.push(Command::new("mep.beside",l.text("Evenwijdig","Parallel run"),go(Message::RunBeside))
                .icon(small("draw.line"),large("draw.line")).enabled(!app.selected_runs().is_empty()));
            list.push(Command::new("mep.offset",l.text("Sprong","Offset"),go(Message::OffsetRuns))
                .icon(small("draw.line"),large("draw.line")).enabled(app.selected_beside().is_some()));
            list.push(Command::new("mep.sleeve",l.text("Doorvoeren","Sleeves"),go(Message::SleeveRuns))
                .icon(small("draw.line"),large("draw.line")).enabled(!app.selected_runs().is_empty()));
            list.push(Command::new("mep.cap",l.text("Eindkap","Cap ends"),go(Message::CapOpenEnds))
                .icon(small("draw.line"),large("draw.line")).enabled(app.selected_open_runs()));
            list.push(Command::new("mep.route",l.text("Maatgevende route","Critical route"),go(Message::SelectRoute))
                .icon(small("draw.line"),large("draw.line")).enabled(!app.modeller.routes.is_empty()));
            for (id, runs, name) in [("mep.loss-routes", false, l.text("Drukverlies per route", "Pressure loss per route")), ("mep.loss-runs", true, l.text("Kanalen en leidingen", "Ducts and pipes"))] {
                list.push(Command::new(id,name,go(Message::PressureSchedule(runs)))
                    .icon(small("panel.schedules"),large("panel.schedules"))
                    .detail(if runs { l.text("Maakt een staat van alle kanalen en leidingen met wat erdoor stroomt, de snelheid en de wrijving.","Makes a schedule of all ducts and pipes with what flows through them, the speed and the friction.") }
                        else { l.text("Maakt een staat van het drukverlies tot elk eindpunt en wat daar af te regelen is.","Makes a schedule of the pressure lost on the way to every terminal and what is to be throttled there.") })
                    .enabled(!app.modeller.flows.is_empty()));
            }
            list.push(Command::new("mep.loss-report",l.text("Rapport drukverlies","Pressure loss report"),go(Message::PressureReport))
                .icon(small("panel.schedules"),large("panel.schedules"))
                .detail(l.text("Maakt een PDF per net: de uitgangspunten, de maatgevende route stap voor stap en wat elk eindpunt verliest.","Makes a PDF per network: what it is worked out with, the critical route step by step and what every terminal loses."))
                .enabled(!app.modeller.routes.is_empty()));
            list.push(Command::new("mep.pieces",l.text("Zaagstaat","Cutting list"),go(Message::CuttingList))
                .icon(small("panel.schedules"),large("panel.schedules"))
                .detail(l.text("Maakt een staat van de stukken waaruit kanalen, leidingen, kabelgoten en buizen gezaagd worden: de lengte tussen de hulpstukken, hele handelslengtes en het reststuk.","Makes a schedule of the pieces that ducts, pipes, cable trays and conduits are cut of: the length between the fittings, whole stock lengths and the rest."))
                .enabled(!app.modeller.systems.is_empty()));
            list.push(Command::new("mep.check",l.text("Installaties controleren","Check services"),go(Message::CheckServices))
                .icon(small("panel.schedules"),large("panel.schedules"))
                .detail(l.text("Maakt een staat van wat nog niet klopt: open uiteinden, wat nergens op aangesloten is, overbelaste groepen en te volle kabelgoten.","Makes a schedule of what is not right yet: open ends, what is not connected, overloaded circuits and cable trays that are too full."))
                .enabled(loaded));
            for by in suite_app::app::kinds::modeller::pressure::RunColour::ALL {
                let on=app.modeller.run_colours.by==Some(by);
                list.push(Command::new(by.command(),by.label(l),go(Message::ColourRuns((!on).then_some(by))))
                    .icon(small("draw.filled-area"),large("draw.filled-area")).mode(on).enabled(loaded));
            }
        }
    }
}
