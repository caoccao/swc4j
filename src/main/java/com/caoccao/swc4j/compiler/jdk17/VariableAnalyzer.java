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
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.miscs.Swc4jAstCatchClause;
import com.caoccao.swc4j.ast.pat.*;
import com.caoccao.swc4j.ast.stmt.*;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Analyzes the variable declarations of a function and gives every declaration a slot, before the code of
 * the function is generated.
 * <p>
 * The scopes are the same as those of the code generation, which finds the variable of a declaration again
 * with {@link LocalVariableTable#enterDeclaration(ISwc4jAst)}.
 */
public final class VariableAnalyzer {
    private final ByteCodeCompiler compiler;
    /**
     * The types of the return statements, or null if nothing asks for them.
     */
    private List<String> returnTypes;

    /**
     * Constructs a variable analyzer with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public VariableAnalyzer(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    private void analyzeFunctionBody(Swc4jAstFunctionBody functionBody, List<String> functionReturnTypes)
            throws Swc4jByteCodeCompilerException {
        List<String> outerReturnTypes = returnTypes; // The body can be the one of a nested function
        returnTypes = functionReturnTypes;
        try {
            for (ISwc4jAstStmt stmt : functionBody.getStmts()) {
                analyzeStatement(stmt);
            }
        } finally {
            returnTypes = outerReturnTypes;
        }
    }

    /**
     * Give a parameter its slot. A parameter with a destructuring pattern has a slot without a name.
     *
     * @param pat  the pattern of the parameter
     * @param type the type of the parameter
     * @return the slot
     */
    public int analyzeParameter(ISwc4jAstPat pat, String type) {
        ISwc4jAstPat innerPat = pat instanceof Swc4jAstAssignPat assignPat ? assignPat.getLeft()
                : pat instanceof Swc4jAstRestPat restPat ? restPat.getArg() : pat;
        if (innerPat instanceof Swc4jAstBindingIdent bindingIdent) {
            return declareVariable(bindingIdent, type, true).index();
        }
        return compiler.getMemory().getCompilationContext().getLocalVariableTable().allocateTemporary(type);
    }

    /**
     * Analyzes the parameters of a function and allocates their slots.
     *
     * @param function the function
     * @throws Swc4jByteCodeCompilerException if analysis fails
     */
    public void analyzeParameters(Swc4jAstFunction function) throws Swc4jByteCodeCompilerException {
        for (Swc4jAstParam param : function.getParams()) {
            analyzeParameter(param.getPat(), compiler.getTypeResolver().extractParameterType(param.getPat()));
        }
    }

    private void analyzeStatement(ISwc4jAstStmt stmt) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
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
                    if (localVariableTable.enterDeclaration(bindingIdent) == null) {
                        declareVariable(bindingIdent,
                                compiler.getTypeResolver().extractType(bindingIdent, declarator.getInit()), false);
                    }
                }
            }
        } else if (stmt instanceof Swc4jAstForStmt forStmt) {
            localVariableTable.enterScope();
            if (forStmt.getInit().isPresent() && forStmt.getInit().get() instanceof Swc4jAstVarDecl varDecl) {
                analyzeVarDecl(varDecl);
            }
            analyzeStatement(forStmt.getBody());
            localVariableTable.exitScope();
        } else if (stmt instanceof Swc4jAstForInStmt forInStmt) {
            // The type of the loop variable depends on the iterable, so the loop declares it
            analyzeStatements(List.of(forInStmt.getBody()));
        } else if (stmt instanceof Swc4jAstForOfStmt forOfStmt) {
            analyzeStatements(List.of(forOfStmt.getBody()));
        } else if (stmt instanceof Swc4jAstIfStmt ifStmt) {
            analyzeStatement(ifStmt.getCons());
            if (ifStmt.getAlt().isPresent()) {
                analyzeStatement(ifStmt.getAlt().get());
            }
        } else if (stmt instanceof Swc4jAstWhileStmt whileStmt) {
            analyzeStatement(whileStmt.getBody());
        } else if (stmt instanceof Swc4jAstDoWhileStmt doWhileStmt) {
            analyzeStatement(doWhileStmt.getBody());
        } else if (stmt instanceof Swc4jAstLabeledStmt labeledStmt) {
            analyzeStatement(labeledStmt.getBody());
        } else if (stmt instanceof Swc4jAstSwitchStmt switchStmt) {
            // All cases are one scope
            List<ISwc4jAstStmt> stmts = new ArrayList<>();
            switchStmt.getCases().forEach(switchCase -> stmts.addAll(switchCase.getCons()));
            analyzeStatements(stmts);
        } else if (stmt instanceof Swc4jAstBlockStmt blockStmt) {
            analyzeStatements(blockStmt.getStmts());
        } else if (stmt instanceof Swc4jAstTryStmt tryStmt) {
            analyzeStatements(tryStmt.getBlock().getStmts());
            if (tryStmt.getHandler().isPresent()) {
                Swc4jAstCatchClause catchClause = tryStmt.getHandler().get();
                localVariableTable.enterScope();
                if (catchClause.getParam().isPresent()
                        && catchClause.getParam().get() instanceof Swc4jAstBindingIdent bindingIdent) {
                    String type = bindingIdent.getTypeAnn().isPresent()
                            ? compiler.getTypeResolver().mapTsTypeToDescriptor(bindingIdent.getTypeAnn().get().getTypeAnn())
                            : ConstantJavaType.LJAVA_LANG_THROWABLE;
                    if (localVariableTable.enterDeclaration(bindingIdent) == null) {
                        declareVariable(bindingIdent, type, true);
                    }
                }
                analyzeStatements(catchClause.getBody().getStmts());
                localVariableTable.exitScope();
            }
            if (tryStmt.getFinalizer().isPresent()) {
                analyzeStatements(tryStmt.getFinalizer().get().getStmts());
            }
        }
    }

    private void analyzeStatements(List<ISwc4jAstStmt> stmts) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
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
        CompilationContext context = compiler.getMemory().getCompilationContext();
        // let and var are mutable, const is not
        boolean isMutable = varDecl.getKind() != Swc4jAstVarDeclKind.Const;
        for (Swc4jAstVarDeclarator declarator : varDecl.getDecls()) {
            if (declarator.getName() instanceof Swc4jAstBindingIdent bindingIdent) {
                if (context.getLocalVariableTable().enterDeclaration(bindingIdent) != null) {
                    continue; // The declaration is analyzed already
                }
                String varName = bindingIdent.getId().getSym();
                if (varDecl.getKind() == Swc4jAstVarDeclKind.Var
                        && context.getLocalVariableTable().enterFunctionDeclaration(bindingIdent, null, varName) != null) {
                    // The function has one variable for all of its var declarations with the name
                    continue;
                }
                String varType = compiler.getTypeResolver().extractType(bindingIdent, declarator.getInit());
                LocalVariable localVariable = declareVariable(bindingIdent, varType, isMutable);
                if (varDecl.getKind() == Swc4jAstVarDeclKind.Var) {
                    context.getLocalVariableTable().enterFunctionDeclaration(bindingIdent, localVariable, varName);
                }
                GenericTypeInfo genericTypeInfo = compiler.getTypeResolver().extractGenericTypeInfo(bindingIdent);
                if (genericTypeInfo != null) {
                    context.getGenericTypeInfoMap().put(varName, genericTypeInfo);
                }
                if (declarator.getInit().isPresent() && ConstantJavaType.LJAVA_UTIL_ARRAYLIST.equals(varType)
                        && AstUtils.stripParentheses(declarator.getInit().get()) instanceof Swc4jAstArrayLit arrayLit) {
                    context.getArrayElementTypes().put(varName, compiler.getTypeResolver().inferArrayElementType(arrayLit));
                }
            }
        }
    }

    /**
     * Analyzes all variable declarations in a function body.
     *
     * @param functionBody the function body to analyze
     * @throws Swc4jByteCodeCompilerException if analysis fails
     */
    public void analyzeVariableDeclarations(Swc4jAstFunctionBody functionBody) throws Swc4jByteCodeCompilerException {
        analyzeFunctionBody(functionBody, null);
    }

    /**
     * Analyzes all variable declarations in a static block, which has a scope of its own.
     *
     * @param blockStmt the static block to analyze
     * @throws Swc4jByteCodeCompilerException if analysis fails
     */
    public void analyzeVariableDeclarations(Swc4jAstBlockStmt blockStmt) throws Swc4jByteCodeCompilerException {
        analyzeStatements(blockStmt.getStmts());
    }

    /**
     * Declare a variable in the current scope.
     *
     * @param bindingIdent the declaration
     * @param type         the descriptor
     * @param isMutable    true if the variable can be assigned
     * @return the variable
     */
    public LocalVariable declareVariable(Swc4jAstBindingIdent bindingIdent, String type, boolean isMutable) {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String name = bindingIdent.getId().getSym();
        return context.getLocalVariableTable().declareVariable(
                bindingIdent, name, type, isMutable, context.isSharedDeclaration(bindingIdent));
    }

    /**
     * Infer the types of the values that a function returns. Every value is seen with the variables of its scope.
     *
     * @param functionBody the body, whose declarations are analyzed already
     * @return the types of all return statements: void without a value, or null for a null
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public List<String> inferReturnTypes(Swc4jAstFunctionBody functionBody) throws Swc4jByteCodeCompilerException {
        List<String> types = new ArrayList<>();
        analyzeFunctionBody(functionBody, types);
        return types;
    }
}
