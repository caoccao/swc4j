/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17;

import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunctionBody;
import com.caoccao.swc4j.ast.clazz.Swc4jAstParam;
import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstForHead;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.miscs.Swc4jAstCatchClause;
import com.caoccao.swc4j.ast.pat.*;
import com.caoccao.swc4j.ast.stmt.*;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeQuery;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.IterationUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.PatternExtractionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.TypeGuardUtils;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;

/**
 * Declares the variables of a function with their types before the code is generated.
 * <p>
 * The scopes and the types have to be the same as in the code generation, so both use the same functions for
 * loops, patterns and catch clauses.
 */
public final class VariableAnalyzer {
    private static final int MAX_INFERENCE_PASSES = 8;
    private final ByteCodeCompiler compiler;
    /**
     * The variables that the blocks around the current statement declare after it, the innermost block last.
     */
    private final List<Map<String, LaterVariable>> laterVariables = new ArrayList<>();
    /**
     * The types of the return statements that are analyzed, or null if they are not needed.
     */
    private List<GenericTypeInfo.ElementType> returnTypes;

    /**
     * Instantiates a new Variable analyzer.
     *
     * @param compiler the compiler
     */
    public VariableAnalyzer(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    /**
     * Get a parameter without its default value and without the dots of a rest parameter.
     *
     * @param pat the parameter
     * @return the name or the pattern
     */
    public static ISwc4jAstPat getParameterPattern(ISwc4jAstPat pat) {
        return pat instanceof Swc4jAstAssignPat assignPat ? getParameterPattern(assignPat.getLeft())
                : pat instanceof Swc4jAstRestPat restPat ? restPat.getArg() : pat;
    }

    /**
     * Analyze a statement that only runs if a condition has an outcome.
     */
    private void analyzeGuarded(ISwc4jAstExpr testExpr, boolean outcome, ISwc4jAstStmt stmt)
            throws Swc4jByteCodeCompilerException {
        TypeGuardUtils.enter(compiler, testExpr, outcome);
        try {
            analyzeStatements(List.of(stmt));
        } finally {
            TypeGuardUtils.exit(compiler);
        }
    }

    /**
     * Analyze a loop over the elements of a collection.
     */
    private void analyzeIteration(
            ISwc4jAstForHead forHead, GenericTypeInfo.ElementType elementType, ISwc4jAstStmt body)
            throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = getLocalVariableTable();
        localVariableTable.enterScope();
        if (forHead instanceof Swc4jAstVarDecl varDecl && !varDecl.getDecls().isEmpty()) {
            PatternExtractionUtils.declare(
                    compiler, varDecl.getDecls().get(0).getName(), elementType, varDecl.getKind());
        }
        analyzeStatements(List.of(body));
        localVariableTable.exitScope();
    }

    /**
     * Declare the variable of a parameter. The variables of a pattern are declared later, because they are read from the
     * parameter.
     *
     * @param pat  the parameter
     * @param type the type descriptor
     * @param slot the slot of the parameter
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void analyzeParameter(ISwc4jAstPat pat, GenericTypeInfo.ElementType type, int slot)
            throws Swc4jByteCodeCompilerException {
        if (getParameterPattern(pat) instanceof Swc4jAstBindingIdent bindingIdent) {
            declareParameter(bindingIdent, compiler.getTypeResolver().toVariableType(pat, type), slot);
        }
    }

    /**
     * Declare the parameters of a function.
     *
     * @param pats  the parameters
     * @param types the types of the parameters
     * @return the slots of the parameters
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public int[] analyzeParameters(List<? extends ISwc4jAstPat> pats, List<GenericTypeInfo.ElementType> types)
            throws Swc4jByteCodeCompilerException {
        return analyzeParameters(pats, types, List.of());
    }

    /**
     * Declare the parameters of a constructor of a class expression.
     *
     * @param pats              the parameters
     * @param types             the types of the parameters
     * @param capturedVariables the variables around the class that the constructor gets after its parameters
     * @return the slots of the parameters
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public int[] analyzeParameters(
            List<? extends ISwc4jAstPat> pats,
            List<GenericTypeInfo.ElementType> types,
            List<CapturedVariable> capturedVariables) throws Swc4jByteCodeCompilerException {
        return analyzeParameters(pats, types, capturedVariables, new int[0], false);
    }

    /** Reserve omission masks before captures and local holders in a shared body entry. */
    public int[] analyzeParameters(List<? extends ISwc4jAstPat> pats, List<GenericTypeInfo.ElementType> types,
                                   List<CapturedVariable> capturedVariables, int[] masks, boolean constructor)
            throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = getLocalVariableTable();
        // The slots of the parameters are consecutive, so the holders of shared parameters follow all of them
        int[] slots = types.stream().mapToInt(type -> localVariableTable.allocateTemporary(type.type())).toArray();
        for (int i = 0; i < masks.length; i++) {
            masks[i] = localVariableTable.allocateTemporary(ConstantJavaType.ABBR_INTEGER);
        }
        if (masks.length > 0 && constructor) {
            localVariableTable.allocateTemporary(ConstantJavaType.LJAVA_LANG_VOID);
        }
        MethodGenerationUtils.declareCapturedVariables(compiler, capturedVariables);
        localVariableTable.setParameters();
        for (int i = 0; i < slots.length; i++) {
            analyzeParameter(pats.get(i), types.get(i), slots[i]);
        }
        for (int i = 0; i < slots.length; i++) {
            declareParameterNames(pats.get(i), types.get(i));
        }
        return slots;
    }

    /**
     * Declare the parameters of a function with their declared types.
     *
     * @param function the function
     * @return the slots of the parameters
     * @throws Swc4jByteCodeCompilerException if a type cannot be resolved
     */
    public int[] analyzeParameters(Swc4jAstFunction function) throws Swc4jByteCodeCompilerException {
        List<ISwc4jAstPat> pats = function.getParams().stream().map(Swc4jAstParam::getPat).toList();
        return analyzeParameters(pats, inferParameterTypes(pats));
    }

    private void analyzeStatement(ISwc4jAstStmt stmt) throws Swc4jByteCodeCompilerException {
        TypeGuardUtils.enterStatement(compiler, stmt);
        analyzeStatementByType(stmt);
        TypeGuardUtils.exitStatement(compiler, stmt);
    }

    private void analyzeStatementByType(ISwc4jAstStmt stmt) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = getLocalVariableTable();
        if (stmt instanceof Swc4jAstFnDecl || stmt instanceof Swc4jAstClassDecl) {
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), stmt,
                    stmt instanceof Swc4jAstFnDecl ? "Functions inside of functions are not supported. Use an arrow function"
                            : "Classes inside of functions are not supported. Move the declaration out of the function");
        }
        if (stmt instanceof Swc4jAstVarDecl varDecl) {
            analyzeVarDecl(varDecl);
        } else if (stmt instanceof Swc4jAstReturnStmt returnStmt) {
            if (returnTypes != null) {
                returnTypes.add(returnStmt.getArg().isEmpty()
                        ? new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_VOID, null)
                        : inferReturnType(returnStmt.getArg().get()));
            }
        } else if (stmt instanceof Swc4jAstUsingDecl usingDecl) {
            for (Swc4jAstVarDeclarator declarator : usingDecl.getDecls()) {
                if (declarator.getName() instanceof Swc4jAstBindingIdent bindingIdent) {
                    declareVariable(bindingIdent, declarator, Swc4jAstVarDeclKind.Const);
                }
            }
        } else if (stmt instanceof Swc4jAstForStmt forStmt) {
            // The variables of a loop head are only visible in the loop
            localVariableTable.enterScope();
            if (forStmt.getInit().isPresent() && forStmt.getInit().get() instanceof Swc4jAstVarDecl varDecl) {
                analyzeVarDecl(varDecl);
            }
            if (forStmt.getTest().isPresent()) {
                analyzeGuarded(forStmt.getTest().get(), true, forStmt.getBody());
            } else {
                analyzeStatements(List.of(forStmt.getBody()));
            }
            localVariableTable.exitScope();
        } else if (stmt instanceof Swc4jAstForInStmt forInStmt) {
            analyzeIteration(forInStmt.getLeft(), new GenericTypeInfo.ElementType(
                    ConstantJavaType.LJAVA_LANG_STRING, null), forInStmt.getBody());
        } else if (stmt instanceof Swc4jAstForOfStmt forOfStmt) {
            analyzeIteration(forOfStmt.getLeft(),
                    IterationUtils.getElementType(compiler, forOfStmt), forOfStmt.getBody());
        } else if (stmt instanceof Swc4jAstIfStmt ifStmt) {
            analyzeGuarded(ifStmt.getTest(), true, ifStmt.getCons());
            if (ifStmt.getAlt().isPresent()) {
                analyzeGuarded(ifStmt.getTest(), false, ifStmt.getAlt().get());
            }
        } else if (stmt instanceof Swc4jAstWhileStmt whileStmt) {
            analyzeGuarded(whileStmt.getTest(), true, whileStmt.getBody());
        } else if (stmt instanceof Swc4jAstDoWhileStmt doWhileStmt) {
            analyzeStatements(List.of(doWhileStmt.getBody()));
        } else if (stmt instanceof Swc4jAstLabeledStmt labeledStmt) {
            analyzeStatement(labeledStmt.getBody());
        } else if (stmt instanceof Swc4jAstSwitchStmt switchStmt) {
            // The clauses share the variables, but each one has the types of its labels
            localVariableTable.enterScope();
            for (int i = 0; i < switchStmt.getCases().size(); i++) {
                TypeGuardUtils.enterClause(compiler, switchStmt, i);
                try {
                    analyzeStatementList(switchStmt.getCases().get(i).getCons());
                } finally {
                    TypeGuardUtils.exit(compiler);
                }
            }
            localVariableTable.exitScope();
        } else if (stmt instanceof Swc4jAstBlockStmt blockStmt) {
            analyzeStatements(blockStmt.getStmts());
        } else if (stmt instanceof Swc4jAstTryStmt tryStmt) {
            analyzeStatements(tryStmt.getBlock().getStmts());
            // The other clauses run after some of the assignments
            TypeGuardUtils.exitStatement(compiler, tryStmt.getBlock());
            if (tryStmt.getHandler().isPresent()) {
                Swc4jAstCatchClause catchClause = tryStmt.getHandler().get();
                localVariableTable.enterScope();
                if (catchClause.getParam().isPresent()) {
                    ISwc4jAstPat pat = catchClause.getParam().get();
                    PatternExtractionUtils.declare(compiler, pat,
                            new GenericTypeInfo.ElementType(getCatchType(pat), null), Swc4jAstVarDeclKind.Let);
                }
                analyzeStatements(catchClause.getBody().getStmts());
                localVariableTable.exitScope();
                TypeGuardUtils.exitStatement(compiler, catchClause.getBody());
            }
            if (tryStmt.getFinalizer().isPresent()) {
                analyzeStatements(tryStmt.getFinalizer().get().getStmts());
            }
        }
    }

    private void analyzeStatementList(List<ISwc4jAstStmt> stmts) throws Swc4jByteCodeCompilerException {
        int guardCount = 1;
        Map<String, LaterVariable> blockVariables = getLaterVariables(stmts);
        laterVariables.add(blockVariables);
        TypeGuardUtils.enterBlock(compiler);
        try {
            for (ISwc4jAstStmt stmt : stmts) {
                analyzeStatement(stmt);
                PatternExtractionUtils.getDeclaredNames(stmt)
                        .forEach(bindingIdent -> blockVariables.remove(bindingIdent.getId().getSym()));
                if (TypeGuardUtils.enterAfter(compiler, stmt)) {
                    guardCount++;
                }
            }
        } finally {
            laterVariables.remove(laterVariables.size() - 1);
            for (; guardCount > 0; guardCount--) {
                TypeGuardUtils.exit(compiler);
            }
        }
    }

    /**
     * Analyze statements that have a scope of their own.
     */
    private void analyzeStatements(List<ISwc4jAstStmt> stmts) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = getLocalVariableTable();
        localVariableTable.enterScope();
        try {
            analyzeStatementList(stmts);
        } finally {
            localVariableTable.exitScope();
        }
    }

    private void analyzeVarDecl(Swc4jAstVarDecl varDecl) throws Swc4jByteCodeCompilerException {
        for (Swc4jAstVarDeclarator declarator : varDecl.getDecls()) {
            if (declarator.getName() instanceof Swc4jAstBindingIdent bindingIdent) {
                declareVariable(bindingIdent, declarator, varDecl.getKind());
            } else if (declarator.getInit().isPresent()) {
                GenericTypeInfo.ElementType type;
                try {
                    type = compiler.getTypeResolver().inferElementType(declarator.getInit().get());
                } catch (PendingTypeException e) {
                    type = new GenericTypeInfo.ElementType(TypeResolver.TYPE_PENDING, null);
                }
                PatternExtractionUtils.declare(compiler, declarator.getName(),
                        type.type() == null ? GenericTypeInfo.ElementType.OBJECT : type, varDecl.getKind());
            }
        }
    }

    /**
     * Analyzes the variable declarations in the body of a function or in a static block. The variables are declared
     * in the current scope.
     *
     * @param stmts the statements
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void analyzeVariableDeclarations(List<ISwc4jAstStmt> stmts) throws Swc4jByteCodeCompilerException {
        analyzeVariableDeclarations(stmts, null);
    }

    private void analyzeVariableDeclarations(
            List<ISwc4jAstStmt> stmts, List<GenericTypeInfo.ElementType> functionReturnTypes)
            throws Swc4jByteCodeCompilerException {
        List<GenericTypeInfo.ElementType> outerReturnTypes = returnTypes;
        returnTypes = functionReturnTypes;
        try {
            analyzeStatementList(stmts);
        } finally {
            returnTypes = outerReturnTypes;
        }
    }

    private void checkDuplicate(ISwc4jAst ast, String name) throws Swc4jByteCodeCompilerException {
        if (getLocalVariableTable().getVariableInScope(name) != null) {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    "Duplicate declaration of " + name + " in the same scope");
        }
    }

    private void declareParameter(Swc4jAstBindingIdent bindingIdent, GenericTypeInfo.ElementType type, int slot)
            throws Swc4jByteCodeCompilerException {
        String name = bindingIdent.getId().getSym();
        checkDuplicate(bindingIdent, name);
        getLocalVariableTable().declareVariable(bindingIdent, name, type.type(), slot, true,
                getContext().isSharedDeclaration(bindingIdent),
                new LocalVariable.Details(type.genericTypeInfo(), null, null));
    }

    /**
     * Declare the variables of a parameter that is a pattern.
     *
     * @param pat  the parameter
     * @param type the type of the parameter
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void declareParameterNames(ISwc4jAstPat pat, GenericTypeInfo.ElementType type)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstPat innerPat = getParameterPattern(pat);
        if (!(innerPat instanceof Swc4jAstBindingIdent)) {
            PatternExtractionUtils.declare(compiler, innerPat, type, Swc4jAstVarDeclKind.Let);
        }
    }

    /**
     * Declare a variable, unless the analysis has declared it already.
     *
     * @param bindingIdent the declaration
     * @param type         the type descriptor
     * @param details      what is known beyond the type
     * @param kind         the kind of the declaration
     * @return the variable
     */
    public LocalVariable declareVariable(
            Swc4jAstBindingIdent bindingIdent, String type, LocalVariable.Details details, Swc4jAstVarDeclKind kind)
            throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = getLocalVariableTable();
        LocalVariable localVariable = localVariableTable.enterDeclaration(bindingIdent);
        if (localVariable != null) {
            return localVariable;
        }
        String name = bindingIdent.getId().getSym();
        if (kind == Swc4jAstVarDeclKind.Var) {
            // var can declare the same variable several times, e.g. in different loops
            localVariable = localVariableTable.getVariableInFunctionScope(name);
            if (localVariable != null) {
                localVariableTable.redeclareVariable(bindingIdent, localVariable);
                return localVariable;
            }
        }
        checkDuplicate(bindingIdent, name);
        localVariable = localVariableTable.declareVariable(bindingIdent, name, type,
                kind != Swc4jAstVarDeclKind.Const, getContext().isSharedDeclaration(bindingIdent), details);
        if (kind == Swc4jAstVarDeclKind.Var) {
            localVariableTable.hoist(localVariable);
        }
        return localVariable;
    }

    /**
     * Declare the variable of a declarator with its annotated type or the type of its initial value, unless the
     * analysis has declared it already.
     *
     * @param bindingIdent the name in the declarator
     * @param declarator   the declarator
     * @param kind         the kind of the declaration
     * @return the variable
     * @throws Swc4jByteCodeCompilerException if the type cannot be resolved
     */
    public LocalVariable declareVariable(
            Swc4jAstBindingIdent bindingIdent, Swc4jAstVarDeclarator declarator, Swc4jAstVarDeclKind kind)
            throws Swc4jByteCodeCompilerException {
        LocalVariable localVariable = getLocalVariableTable().enterDeclaration(bindingIdent);
        if (localVariable != null) {
            return localVariable;
        }
        boolean isConst = kind == Swc4jAstVarDeclKind.Const;
        GenericTypeInfo.ElementType elementType = inferVariableType(bindingIdent, declarator.getInit(), isConst);
        ISwc4jAstExpr initExpr = declarator.getInit().map(AstUtils::stripParentheses).orElse(null);
        if (TypeResolver.TYPE_PENDING.equals(elementType.type()) && initExpr instanceof Swc4jAstArrowExpr arrowExpr
                && BindingAnalyzer.findFreeNames(arrowExpr.getParams(), arrowExpr.getBody()).stream()
                .anyMatch(name -> laterVariables.stream().anyMatch(variables -> variables.containsKey(name)))) {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), arrowExpr,
                    "The type of the result of " + bindingIdent.getId().getSym() + " cannot be inferred, because it "
                            + "depends on a function that depends on it. Add a type annotation");
        }
        return declareVariable(bindingIdent, elementType.type(), new LocalVariable.Details(
                elementType.genericTypeInfo(), isConst ? declarator.getInit().orElse(null) : null,
                isConst || bindingIdent.getTypeAnn().isPresent() ? null : bindingIdent), kind);
    }

    /**
     * Get the type that a catch clause handles, which is Throwable for any and unknown.
     *
     * @param pat the parameter of the catch clause
     * @return the type descriptor
     * @throws Swc4jByteCodeCompilerException if the type cannot be resolved
     */
    public String getCatchType(ISwc4jAstPat pat) throws Swc4jByteCodeCompilerException {
        var typeAnn = compiler.getTypeResolver().getTypeAnn(pat);
        String type = typeAnn.isEmpty() ? ConstantJavaType.LJAVA_LANG_OBJECT
                : compiler.getTypeResolver().mapTsTypeToDescriptor(typeAnn.get().getTypeAnn());
        return ConstantJavaType.LJAVA_LANG_OBJECT.equals(type) ? ConstantJavaType.LJAVA_LANG_THROWABLE : type;
    }

    private CompilationContext getContext() {
        return compiler.getMemory().getCompilationContext();
    }

    /**
     * Get the variables of a block that functions can use before their declaration.
     */
    private Map<String, LaterVariable> getLaterVariables(List<ISwc4jAstStmt> stmts) {
        Map<String, LaterVariable> variables = new LinkedHashMap<>();
        for (ISwc4jAstStmt stmt : stmts) {
            if (stmt instanceof Swc4jAstVarDecl varDecl) {
                for (Swc4jAstVarDeclarator declarator : varDecl.getDecls()) {
                    for (Swc4jAstBindingIdent bindingIdent : PatternExtractionUtils.getDeclaredNames(declarator)) {
                        variables.putIfAbsent(bindingIdent.getId().getSym(),
                                new LaterVariable(declarator, varDecl.getKind(), getContext()));
                    }
                }
            }
        }
        return variables;
    }

    private LocalVariableTable getLocalVariableTable() {
        return getContext().getLocalVariableTable();
    }

    /**
     * Infer the type of a variable from its declaration, which can be a pattern.
     */
    private GenericTypeInfo.ElementType inferDeclaredType(LaterVariable variable, String name)
            throws Swc4jByteCodeCompilerException {
        Swc4jAstVarDeclarator declarator = variable.declarator;
        if (declarator.getName() instanceof Swc4jAstBindingIdent bindingIdent) {
            return inferVariableType(
                    bindingIdent, declarator.getInit(), variable.kind == Swc4jAstVarDeclKind.Const);
        }
        GenericTypeInfo.ElementType type = declarator.getInit().isEmpty()
                ? GenericTypeInfo.ElementType.OBJECT : inferReturnType(declarator.getInit().get());
        if (type == null) {
            return new GenericTypeInfo.ElementType(TypeResolver.TYPE_PENDING, null);
        }
        // The declaration of the pattern itself follows later
        CompilationContext context = compiler.getMemory().pushCompilationContext(false);
        try {
            context.inheritTypeParameters(variable.context);
            PatternExtractionUtils.declare(compiler, declarator.getName(),
                    type.type() == null ? GenericTypeInfo.ElementType.OBJECT : type, variable.kind);
            LocalVariable localVariable = context.getLocalVariableTable().getVariable(name);
            return new GenericTypeInfo.ElementType(localVariable.type(), localVariable.details().genericTypeInfo());
        } finally {
            compiler.getMemory().popCompilationContext();
        }
    }

    /**
     * Infer the type of a variable that a function uses before its declaration.
     *
     * @param name the name of the variable
     * @return the type, {@link TypeResolver#TYPE_PENDING} if it depends on the function, or null if no block around the
     * function declares the variable later
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferLaterType(String name) throws Swc4jByteCodeCompilerException {
        Map<String, LaterVariable> blockVariables = null;
        for (int i = laterVariables.size() - 1; i >= 0 && blockVariables == null; i--) {
            blockVariables = laterVariables.get(i).containsKey(name) ? laterVariables.get(i) : null;
        }
        return blockVariables == null ? null : inferLaterType(blockVariables, name);
    }

    private GenericTypeInfo.ElementType inferLaterType(Map<String, LaterVariable> blockVariables, String name)
            throws Swc4jByteCodeCompilerException {
        LaterVariable variable = blockVariables.get(name);
        if (variable.type != null) {
            return variable.type;
        }
        boolean isFirst = blockVariables.values().stream().allMatch(otherVariable -> otherVariable.type == null
                || !TypeResolver.TYPE_PENDING.equals(otherVariable.type.type()));
        // A variable that depends on itself has no type yet
        variable.type = new GenericTypeInfo.ElementType(TypeResolver.TYPE_PENDING, null);
        CompilationContext context = variable.context;
        Set<String> declaredNames = new HashSet<>();
        compiler.getMemory().getScopedCompilationContext().enterScope(context);
        try {
            for (String otherName : blockVariables.keySet()) {
                if (otherName.equals(name)) {
                    break;
                }
                if (context.getInferredType(otherName, null) == null) {
                    // The initializer can use the variables before it
                    GenericTypeInfo.ElementType type = inferLaterType(blockVariables, otherName);
                    context.getCapturedVariables().put(otherName, new CapturedVariable(otherName, null, type.type(), false,
                            type.type(), false, new LocalVariable.Details(type.genericTypeInfo(), null, null)));
                    declaredNames.add(otherName);
                }
            }
            variable.type = inferDeclaredType(variable, name);
        } finally {
            context.getCapturedVariables().keySet().removeAll(declaredNames);
            compiler.getMemory().popCompilationContext();
        }
        GenericTypeInfo.ElementType type = variable.type;
        if (isFirst) {
            // The types that are still pending can be known the next time
            blockVariables.values().stream().filter(otherVariable -> otherVariable.type != null
                            && TypeResolver.TYPE_PENDING.equals(otherVariable.type.type()))
                    .forEach(otherVariable -> otherVariable.type = null);
        }
        return type;
    }

    /**
     * Infer the type of an arrow function that calls itself. The first pass ignores the results that depend on the
     * function, and the following ones use the type of the pass before.
     */
    private GenericTypeInfo.ElementType inferRecursiveFunctionType(Swc4jAstArrowExpr arrowExpr, String name)
            throws Swc4jByteCodeCompilerException {
        CompilationContext context = getContext();
        CapturedVariable outerVariable = context.getCapturedVariable(name);
        GenericTypeInfo.ElementType type = new GenericTypeInfo.ElementType(TypeResolver.TYPE_PENDING, null);
        try {
            for (int i = 0; i < MAX_INFERENCE_PASSES; i++) {
                context.getCapturedVariables().put(name, new CapturedVariable(name, null, type.type(), false,
                        type.type(), false, new LocalVariable.Details(type.genericTypeInfo(), null, null)));
                GenericTypeInfo.ElementType nextType = compiler.getTypeResolver().inferElementType(arrowExpr);
                if (nextType.equals(type)) {
                    break;
                }
                type = nextType;
            }
        } catch (PendingTypeException e) {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), arrowExpr,
                    "The type of the result of " + name + " cannot be inferred, because it always depends on the "
                            + "function itself. Add a type annotation");
        } finally {
            if (outerVariable == null) {
                context.getCapturedVariables().remove(name);
            } else {
                context.getCapturedVariables().put(name, outerVariable);
            }
        }
        return type;
    }

    private GenericTypeInfo.ElementType inferReturnType(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        try {
            return compiler.getTypeResolver().inferElementType(expr);
        } catch (PendingTypeException e) {
            return null;
        }
    }

    /**
     * Infer the types of the return statements of a function.
     *
     * @param functionBody the body of the function
     * @return the types, which are null for the results that depend on a function whose type is being inferred
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public List<GenericTypeInfo.ElementType> inferReturnTypes(Swc4jAstFunctionBody functionBody)
            throws Swc4jByteCodeCompilerException {
        List<GenericTypeInfo.ElementType> types = new ArrayList<>();
        analyzeVariableDeclarations(functionBody.getStmts(), types);
        return types;
    }

    /**
     * Infer defaults from left to right before allocating the consecutive JVM parameter slots.
     *
     * @param pats the parameter patterns
     * @return their types
     * @throws Swc4jByteCodeCompilerException if a parameter cannot be resolved
     */
    public List<GenericTypeInfo.ElementType> inferParameterTypes(List<ISwc4jAstPat> pats)
            throws Swc4jByteCodeCompilerException {
        return inferParameterTypes(pats, (index, type) -> type);
    }

    /** Resolve each parameter in the scope of its predecessors, including their contextual types. */
    public List<GenericTypeInfo.ElementType> inferParameterTypes(List<ISwc4jAstPat> pats, ParameterContext contextual)
            throws Swc4jByteCodeCompilerException {
        TypeResolver resolver = compiler.getTypeResolver();
        List<GenericTypeInfo.ElementType> types = new ArrayList<>();
        boolean hasDefaults = pats.stream().anyMatch(pat -> pat instanceof Swc4jAstAssignPat
                || hasParameterQuery(pat));
        CompilationContext outer = getContext();
        if (hasDefaults) {
            CompilationContext context = compiler.getMemory().pushCompilationContext(outer.isStaticContext());
            context.enterNestedFunction(outer, outer.getCurrentClassInternalName(), outer.isStaticContext());
            context.getLocalVariableTable().setScopes(outer.getLocalVariableTable().getScopes());
            context.getLocalVariableTable().enterScope();
            context.getCapturedVariables().putAll(outer.getCapturedVariables());
        }
        try {
            for (ISwc4jAstPat pat : pats) {
                if (hasParameterQuery(pat)) {
                    compiler.getMemory().getDefaultTypes().remove(pat);
                }
                GenericTypeInfo.ElementType type = contextual.resolve(types.size(), inferParameterType(pats, types.size()));
                types.add(type);
                if (hasParameterQuery(pat)) {
                    compiler.getMemory().getDefaultTypes().put(pat, type);
                }
                if (hasDefaults) {
                    analyzeParameter(pat, type, getLocalVariableTable().allocateTemporary(type.type()));
                    declareParameterNames(pat, type);
                }
            }
        } finally {
            if (hasDefaults) {
                compiler.getMemory().popCompilationContext();
            }
        }
        return types;
    }

    /** Allow an unannotated function default to infer its result from later captured parameters.
     * Eager defaults still see only the parameters already initialized. */
    private GenericTypeInfo.ElementType inferParameterType(List<ISwc4jAstPat> pats, int index)
            throws Swc4jByteCodeCompilerException {
        var resolver = compiler.getTypeResolver();
        var pat = pats.get(index);
        if (pat instanceof Swc4jAstAssignPat assign && resolver.getTypeAnn(assign.getLeft()).isEmpty()
                && !compiler.getMemory().getDefaultTypes().containsKey(pat)) {
            var expr = AstUtils.stripParentheses(assign.getRight());
            var captured = expr instanceof Swc4jAstArrowExpr arrow
                    ? BindingAnalyzer.findFreeNames(arrow.getParams(), arrow.getBody())
                    : expr instanceof Swc4jAstFnExpr fn ? BindingAnalyzer.findFreeNames(
                    fn.getFunction().getParams(), fn.getFunction().getBody().orElse(null)) : Set.<String>of();
            if (!captured.isEmpty()) {
                var locals = getLocalVariableTable();
                locals.enterScope();
                try {
                    for (int i = index + 1; i < pats.size(); i++) {
                        var later = pats.get(i);
                        if (getParameterPattern(later) instanceof Swc4jAstBindingIdent id && captured.contains(id.getId().getSym())) {
                            var type = inferParameterType(pats, i);
                            analyzeParameter(later, type, locals.allocateTemporary(type.type()));
                        }
                    }
                    return resolver.extractParameterElementType(pat);
                } finally {
                    locals.exitScope();
                }
            }
        }
        return resolver.extractParameterElementType(pat);
    }

    /** Applies a callback signature before the next parameter's type queries are resolved. */
    @FunctionalInterface
    public interface ParameterContext {
        GenericTypeInfo.ElementType resolve(int index, GenericTypeInfo.ElementType type) throws Swc4jByteCodeCompilerException;
    }

    private boolean hasParameterQuery(ISwc4jAstPat pat) {
        return compiler.getTypeResolver().getTypeAnn(getParameterPattern(pat))
                .map(annotation -> !annotation.find(Swc4jAstTsTypeQuery.class).isEmpty())
                .orElse(false);
    }

    private GenericTypeInfo.ElementType inferVariableType(
            Swc4jAstBindingIdent bindingIdent, Optional<ISwc4jAstExpr> init, boolean isConst)
            throws Swc4jByteCodeCompilerException {
        TypeResolver typeResolver = compiler.getTypeResolver();
        ISwc4jAstExpr initExpr = init.map(AstUtils::stripParentheses).orElse(null);
        String name = bindingIdent.getId().getSym();
        if (bindingIdent.getTypeAnn().isEmpty() && initExpr instanceof Swc4jAstArrowExpr arrowExpr
                && BindingAnalyzer.findFreeNames(arrowExpr.getParams(), arrowExpr.getBody()).contains(name)) {
            return inferRecursiveFunctionType(arrowExpr, name);
        }
        try {
            return typeResolver.extractElementType(bindingIdent, init, isConst);
        } catch (PendingTypeException e) {
            // The variable has the type of a function whose type is being inferred
            return new GenericTypeInfo.ElementType(TypeResolver.TYPE_PENDING, null);
        }
    }

    /**
     * A variable that is declared after the current statement.
     */
    private static final class LaterVariable {
        private final CompilationContext context;
        private final Swc4jAstVarDeclarator declarator;
        private final Swc4jAstVarDeclKind kind;
        private GenericTypeInfo.ElementType type;

        private LaterVariable(
                Swc4jAstVarDeclarator declarator, Swc4jAstVarDeclKind kind, CompilationContext context) {
            this.declarator = declarator;
            this.kind = kind;
            this.context = context;
        }
    }
}
