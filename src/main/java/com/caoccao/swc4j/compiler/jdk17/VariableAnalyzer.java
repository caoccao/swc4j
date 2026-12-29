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
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstForHead;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.miscs.Swc4jAstCatchClause;
import com.caoccao.swc4j.ast.pat.*;
import com.caoccao.swc4j.ast.stmt.*;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.IterationUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.PatternExtractionUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Declares the variables of a function with their types before the code is generated.
 * <p>
 * The scopes and the types have to be the same as in the code generation, so both use the same functions for
 * loops, patterns and catch clauses.
 */
public final class VariableAnalyzer {
    private final ByteCodeCompiler compiler;
    /**
     * The types of the return statements that are analyzed, or null if they are not needed.
     */
    private List<String> returnTypes;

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
     * Declare one parameter of a function. The names of a destructured parameter are declared separately, because
     * they get their slots after all parameters.
     *
     * @param pat  the parameter
     * @param type the type descriptor
     * @return the slot of the parameter
     * @throws Swc4jByteCodeCompilerException if a type cannot be resolved
     */
    public int analyzeParameter(ISwc4jAstPat pat, String type) throws Swc4jByteCodeCompilerException {
        return getParameterPattern(pat) instanceof Swc4jAstBindingIdent bindingIdent
                ? declareParameter(bindingIdent, type).index() : getLocalVariableTable().allocateTemporary(type);
    }

    /**
     * Declare the parameters of a function. Each parameter gets a slot in order. The names of a destructured
     * parameter get further slots after all parameters.
     *
     * @param pats  the parameters
     * @param types the type descriptors
     * @return the slots of the parameters
     * @throws Swc4jByteCodeCompilerException if a type cannot be resolved
     */
    public int[] analyzeParameters(List<? extends ISwc4jAstPat> pats, List<String> types)
            throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = getLocalVariableTable();
        int[] slots = new int[pats.size()];
        for (int i = 0; i < slots.length; i++) {
            slots[i] = analyzeParameter(pats.get(i), types.get(i));
        }
        localVariableTable.setParameters();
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
        List<String> types = new ArrayList<>();
        for (ISwc4jAstPat pat : pats) {
            types.add(compiler.getTypeResolver().extractParameterType(pat));
        }
        return analyzeParameters(pats, types);
    }

    private void analyzeStatement(ISwc4jAstStmt stmt) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = getLocalVariableTable();
        if (stmt instanceof Swc4jAstVarDecl varDecl) {
            analyzeVarDecl(varDecl);
        } else if (stmt instanceof Swc4jAstReturnStmt returnStmt) {
            if (returnTypes != null) {
                returnTypes.add(returnStmt.getArg().isEmpty() ? ConstantJavaType.ABBR_VOID
                        : compiler.getTypeResolver().inferTypeFromExpr(returnStmt.getArg().get()));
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
            analyzeStatements(List.of(forStmt.getBody()));
            localVariableTable.exitScope();
        } else if (stmt instanceof Swc4jAstForInStmt forInStmt) {
            analyzeIteration(forInStmt.getLeft(), new GenericTypeInfo.ElementType(
                    ConstantJavaType.LJAVA_LANG_STRING, null), forInStmt.getBody());
        } else if (stmt instanceof Swc4jAstForOfStmt forOfStmt) {
            analyzeIteration(forOfStmt.getLeft(),
                    IterationUtils.getElementType(compiler, forOfStmt), forOfStmt.getBody());
        } else if (stmt instanceof Swc4jAstIfStmt ifStmt) {
            analyzeStatements(List.of(ifStmt.getCons()));
            if (ifStmt.getAlt().isPresent()) {
                analyzeStatements(List.of(ifStmt.getAlt().get()));
            }
        } else if (stmt instanceof Swc4jAstWhileStmt whileStmt) {
            analyzeStatements(List.of(whileStmt.getBody()));
        } else if (stmt instanceof Swc4jAstDoWhileStmt doWhileStmt) {
            analyzeStatements(List.of(doWhileStmt.getBody()));
        } else if (stmt instanceof Swc4jAstLabeledStmt labeledStmt) {
            analyzeStatement(labeledStmt.getBody());
        } else if (stmt instanceof Swc4jAstSwitchStmt switchStmt) {
            analyzeStatements(switchStmt.getCases().stream().flatMap(
                    switchCase -> switchCase.getCons().stream()).toList());
        } else if (stmt instanceof Swc4jAstBlockStmt blockStmt) {
            analyzeStatements(blockStmt.getStmts());
        } else if (stmt instanceof Swc4jAstTryStmt tryStmt) {
            analyzeStatements(tryStmt.getBlock().getStmts());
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
            }
            if (tryStmt.getFinalizer().isPresent()) {
                analyzeStatements(tryStmt.getFinalizer().get().getStmts());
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
            for (ISwc4jAstStmt stmt : stmts) {
                analyzeStatement(stmt);
            }
        } finally {
            localVariableTable.exitScope();
        }
    }

    private void analyzeVarDecl(Swc4jAstVarDecl varDecl) throws Swc4jByteCodeCompilerException {
        for (Swc4jAstVarDeclarator declarator : varDecl.getDecls()) {
            if (declarator.getName() instanceof Swc4jAstBindingIdent bindingIdent) {
                declareVariable(bindingIdent, declarator, varDecl.getKind());
            } else if (declarator.getInit().isPresent()) {
                TypeResolver typeResolver = compiler.getTypeResolver();
                String type = typeResolver.inferTypeFromExpr(declarator.getInit().get());
                PatternExtractionUtils.declare(compiler, declarator.getName(), new GenericTypeInfo.ElementType(
                                type == null ? ConstantJavaType.LJAVA_LANG_OBJECT : type,
                                typeResolver.inferGenericTypeInfo(declarator.getInit().get())),
                        varDecl.getKind());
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

    private void analyzeVariableDeclarations(List<ISwc4jAstStmt> stmts, List<String> functionReturnTypes)
            throws Swc4jByteCodeCompilerException {
        List<String> outerReturnTypes = returnTypes;
        returnTypes = functionReturnTypes;
        try {
            for (ISwc4jAstStmt stmt : stmts) {
                analyzeStatement(stmt);
            }
        } finally {
            returnTypes = outerReturnTypes;
        }
    }

    private LocalVariable declareParameter(Swc4jAstBindingIdent bindingIdent, String type)
            throws Swc4jByteCodeCompilerException {
        return getLocalVariableTable().declareVariable(bindingIdent, bindingIdent.getId().getSym(), type, true,
                getContext().isSharedDeclaration(bindingIdent), new LocalVariable.Details(
                        compiler.getTypeResolver().extractGenericTypeInfo(bindingIdent.getTypeAnn()), null));
    }

    /**
     * Declare the names of a destructured parameter.
     *
     * @param pat  the parameter
     * @param type the type descriptor of the parameter
     * @throws Swc4jByteCodeCompilerException if a type cannot be resolved
     */
    public void declareParameterNames(ISwc4jAstPat pat, String type) throws Swc4jByteCodeCompilerException {
        ISwc4jAstPat innerPat = getParameterPattern(pat);
        if (!(innerPat instanceof Swc4jAstBindingIdent)) {
            PatternExtractionUtils.declare(
                    compiler, innerPat, new GenericTypeInfo.ElementType(type, null), Swc4jAstVarDeclKind.Let);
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
            Swc4jAstBindingIdent bindingIdent, String type, LocalVariable.Details details, Swc4jAstVarDeclKind kind) {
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
        TypeResolver typeResolver = compiler.getTypeResolver();
        GenericTypeInfo genericTypeInfo = bindingIdent.getTypeAnn().isPresent() || declarator.getInit().isEmpty()
                ? typeResolver.extractGenericTypeInfo(bindingIdent.getTypeAnn())
                : typeResolver.inferGenericTypeInfo(declarator.getInit().get());
        return declareVariable(
                bindingIdent, typeResolver.extractType(bindingIdent, declarator.getInit()),
                new LocalVariable.Details(genericTypeInfo,
                        kind == Swc4jAstVarDeclKind.Const ? declarator.getInit().orElse(null) : null),
                kind);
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

    private LocalVariableTable getLocalVariableTable() {
        return getContext().getLocalVariableTable();
    }

    /**
     * Get the types of the values that a function returns, and declare its variables.
     *
     * @param functionBody the function body
     * @return the type descriptors of the return statements, null for the null literal
     * @throws Swc4jByteCodeCompilerException if the type of an expression cannot be resolved
     */
    public List<String> inferReturnTypes(Swc4jAstFunctionBody functionBody) throws Swc4jByteCodeCompilerException {
        List<String> types = new ArrayList<>();
        analyzeVariableDeclarations(functionBody.getStmts(), types);
        return types;
    }
}
