coffee::app!(before: || longbox::warm_up(), |cx| {
    longbox::setup(cx);
});
