int published = 17;
static int hidden;
extern int external(void);
int compute(void) {return published + hidden + external();}
