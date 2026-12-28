use bim_core::ElementId;

/// What the properties of an opening element, or of the door or window it is made for, send.
#[derive(Debug, Clone, PartialEq)]
pub enum VoidMessage {
    /// Make an opening for each door and window selected, which follows it.
    Around,
    /// Select this element: the opening of a frame, or the frame of an opening.
    Select(ElementId),
    /// Make an opening in the middle of each wall and floor selected: a round one, or a rectangle.
    In(bool),
    /// The opening selected is round, or a rectangle.
    Round(bool),
    /// The wide face of the opening selected is the interior of its wall (its left), or the
    /// underside of its floor.
    WideLeft(bool),
    /// The opening selected follows its door or window no more.
    LetGo,
    /// The opening selected in a floor is a shaft through every floor over and under it, or goes
    /// through one floor again.
    Shaft(bool),
    /// The sleeves and openings selected are closed with a fire stop of this material of the
    /// library, or with none.
    Stop(Option<String>),
}
