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
            for by in suite_app::app::kinds::modeller::pressure::RunColour::ALL {
                let on=app.modeller.run_colours.by==Some(by);
                list.push(Command::new(by.command(),by.label(l),go(Message::ColourRuns((!on).then_some(by))))
                    .icon(small("draw.filled-area"),large("draw.filled-area")).mode(on).enabled(loaded));
            }
        }
    }
}
